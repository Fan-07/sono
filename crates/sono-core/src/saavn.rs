//! JioSaavn direct API: full-length 320 kbps AAC MP4 streams with no `yt-dlp`,
//! no JS challenge solver, and no login required — works identically on Linux,
//! macOS, Windows, and Android.
//!
//! Encrypted media URLs returned by `search.getResults` are standard Base64-encoded
//! DES-ECB ciphertext using the public 8-byte key `"38346591"` (PKCS#5 padded).
//! All HTTP goes through `net` (`ureq` + `rustls`), so offline mode is always respected.

use std::time::Duration;

use serde_json::Value;

use crate::net;
use crate::online::{enc, WebTrack};

const API_BASE: &str = "https://www.jiosaavn.com/api.php";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DES_KEY: &[u8; 8] = b"38346591";
const TIMEOUT: Duration = Duration::from_secs(10);

// ---------------------------------------------------------------- pure Rust DES-ECB

const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4,
    62, 54, 46, 38, 30, 22, 14, 6, 64, 56, 48, 40, 32, 24, 16, 8,
    57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3,
    61, 53, 45, 37, 29, 21, 13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];

const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31,
    38, 6, 46, 14, 54, 22, 62, 30, 37, 5, 45, 13, 53, 21, 61, 29,
    36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27,
    34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];

const E: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9,
    8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17,
    16, 17, 18, 19, 20, 21, 20, 21, 22, 23, 24, 25,
    24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];

const P: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10,
    2, 8, 24, 14, 32, 27, 3, 9, 19, 13, 30, 6, 22, 11, 4, 25,
];

const PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18,
    10, 2, 59, 51, 43, 35, 27, 19, 11, 3, 60, 52, 44, 36,
    63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22,
    14, 6, 61, 53, 45, 37, 29, 21, 13, 5, 28, 20, 12, 4,
];

const PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10,
    23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2,
    41, 52, 31, 37, 47, 55, 30, 40, 51, 45, 33, 48,
    44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];

const SHIFTS: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];

const SBOX: [[[u8; 16]; 4]; 8] = [
    [
        [14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7],
        [0, 15, 7, 4, 14, 2, 13, 1, 10, 6, 12, 11, 9, 5, 3, 8],
        [4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0],
        [15, 12, 8, 2, 4, 9, 1, 7, 5, 11, 3, 14, 10, 0, 6, 13],
    ],
    [
        [15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10],
        [3, 13, 4, 7, 15, 2, 8, 14, 12, 0, 1, 10, 6, 9, 11, 5],
        [0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15],
        [13, 8, 10, 1, 3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9],
    ],
    [
        [10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8],
        [13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5, 14, 12, 11, 15, 1],
        [13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7],
        [1, 10, 13, 0, 6, 9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12],
    ],
    [
        [7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15],
        [13, 8, 11, 5, 6, 15, 0, 3, 4, 7, 2, 12, 1, 10, 14, 9],
        [10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4],
        [3, 15, 0, 6, 10, 1, 13, 8, 9, 4, 5, 11, 12, 7, 2, 14],
    ],
    [
        [2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9],
        [14, 11, 2, 12, 4, 7, 13, 1, 5, 0, 15, 10, 3, 9, 8, 6],
        [4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14],
        [11, 8, 12, 7, 1, 14, 2, 13, 6, 15, 0, 9, 10, 4, 5, 3],
    ],
    [
        [12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11],
        [10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13, 14, 0, 11, 3, 8],
        [9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6],
        [4, 3, 2, 12, 9, 5, 15, 10, 11, 14, 1, 7, 6, 0, 8, 13],
    ],
    [
        [4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1],
        [13, 0, 11, 7, 4, 9, 1, 10, 14, 3, 5, 12, 2, 15, 8, 6],
        [1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2],
        [6, 11, 13, 8, 1, 4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12],
    ],
    [
        [13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7],
        [1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6, 11, 0, 14, 9, 2],
        [7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8],
        [2, 1, 14, 7, 4, 10, 8, 13, 15, 12, 9, 0, 3, 5, 6, 11],
    ],
];

#[inline]
fn permute(input: u64, table: &[u8], in_bits: u32) -> u64 {
    let mut out = 0u64;
    for &pos in table {
        out = (out << 1) | ((input >> (in_bits - pos as u32)) & 1);
    }
    out
}

fn subkeys(key: &[u8; 8]) -> [u64; 16] {
    let k = u64::from_be_bytes(*key);
    let pk = permute(k, &PC1, 64);
    let mut c = (pk >> 28) as u32 & 0x0FFF_FFFF;
    let mut d = pk as u32 & 0x0FFF_FFFF;
    let mut keys = [0u64; 16];
    for (i, &sh) in SHIFTS.iter().enumerate() {
        c = ((c << sh) | (c >> (28 - sh))) & 0x0FFF_FFFF;
        d = ((d << sh) | (d >> (28 - sh))) & 0x0FFF_FFFF;
        let cd = ((c as u64) << 28) | (d as u64);
        keys[i] = permute(cd, &PC2, 56);
    }
    keys
}

fn feistel(r: u32, k: u64) -> u32 {
    let expanded = permute(r as u64, &E, 32) ^ k;
    let mut out = 0u32;
    for (i, sbox) in SBOX.iter().enumerate() {
        let six = ((expanded >> (42 - i * 6)) & 0x3F) as usize;
        let row = ((six & 0x20) >> 4) | (six & 1);
        let col = (six >> 1) & 0x0F;
        out = (out << 4) | (sbox[row][col] as u32);
    }
    permute(out as u64, &P, 32) as u32
}

fn des_decrypt_block(block: [u8; 8], keys: &[u64; 16]) -> [u8; 8] {
    let x = permute(u64::from_be_bytes(block), &IP, 64);
    let mut l = (x >> 32) as u32;
    let mut r = x as u32;
    for i in (0..16).rev() {
        let prev = l;
        l = r;
        r = prev ^ feistel(r, keys[i]);
    }
    let pre = ((r as u64) << 32) | (l as u64);
    permute(pre, &FP, 64).to_be_bytes()
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Decrypt a JioSaavn `encrypted_media_url` and pick the best bitrate (320 / 160 / 96 kbps).
pub fn decrypt_media_url(encrypted: &str, has_320: bool) -> Option<String> {
    let ct = base64_decode(encrypted.trim())?;
    if ct.is_empty() || !ct.len().is_multiple_of(8) {
        return None;
    }
    let keys = subkeys(DES_KEY);
    let mut pt = Vec::with_capacity(ct.len());
    for &block in ct.as_chunks::<8>().0 {
        pt.extend_from_slice(&des_decrypt_block(block, &keys));
    }
    // strip PKCS#5 padding
    if let Some(&pad) = pt.last()
        && (1..=8).contains(&pad)
        && pt.len() >= pad as usize
        && pt[pt.len() - pad as usize..].iter().all(|&b| b == pad)
    {
        pt.truncate(pt.len() - pad as usize);
    }
    let raw = String::from_utf8(pt).ok()?;
    let url = raw.trim();
    if !url.starts_with("http") {
        return None;
    }
    let target = if has_320 { "_320.mp4" } else { "_160.mp4" };
    if url.contains("_96.mp4") {
        Some(url.replace("_96.mp4", target))
    } else if url.contains("_160.mp4") && has_320 {
        Some(url.replace("_160.mp4", "_320.mp4"))
    } else {
        Some(url.to_string())
    }
}

// ---------------------------------------------------------------- JSON helpers

fn unescape_html(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => unescape_html(x),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn upgrade_image(url: &str) -> String {
    url.replace("-50x50.", "-500x500.").replace("-150x150.", "-500x500.")
}

fn primary_artists(item: &Value) -> String {
    if let Some(arr) = item["more_info"]["artistMap"]["primary_artists"].as_array() {
        let names: Vec<String> = arr.iter().map(|a| s(&a["name"])).filter(|n| !n.is_empty()).collect();
        if !names.is_empty() {
            return names.join(", ");
        }
    }
    let sub = s(&item["subtitle"]);
    sub.split(" - ").next().unwrap_or(&sub).trim().to_string()
}

fn parse_song(item: &Value) -> Option<WebTrack> {
    let id = s(&item["id"]);
    let title = s(&item["title"]);
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let more = &item["more_info"];
    let enc_url = s(&more["encrypted_media_url"]);
    if enc_url.is_empty() {
        return None;
    }
    let has_320 = matches!(more["320kbps"].as_str(), Some("true")) || more["320kbps"].as_bool() == Some(true);
    let stream = decrypt_media_url(&enc_url, has_320)?;
    let duration = s(&more["duration"]).parse::<f64>().unwrap_or(0.0);
    // ignore obvious short snippets
    if duration > 0.0 && duration <= 35.0 {
        return None;
    }
    let artist = primary_artists(item);
    let album = s(&more["album"]);
    let art = Some(s(&item["image"])).filter(|u| u.starts_with("http")).map(|u| upgrade_image(&u));
    let page = Some(s(&item["perma_url"])).filter(|u| u.starts_with("http"));
    let plays = s(&item["play_count"]).parse::<u64>().ok();
    Some(WebTrack {
        id: format!("saavn:{id}"),
        source: "saavn".into(),
        title,
        artist,
        album,
        duration,
        art,
        stream,
        downloadable: true,
        license: None,
        page,
        genre: Some(s(&item["language"])).filter(|g| !g.is_empty()),
        plays,
        isrc: None,
        preview: false,
        canonical: false,
        mine: None,
        quality: Some(if has_320 { "320 kbps" } else { "160 kbps" }.to_string()),
        missing: false,
        firsts: 0,
    })
}

fn get_json(url: &str) -> Result<Value, String> {
    let body = net::get_within(url, &["Accept: application/json"], UA, TIMEOUT)?;
    serde_json::from_slice(&body).map_err(|_| "JioSaavn answered with something unexpected".into())
}

// ---------------------------------------------------------------- public API

/// Search JioSaavn for full-length songs (320 kbps AAC MP4 when available).
pub fn search_songs(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let n = limit.clamp(1, 40);
    let url = format!("{API_BASE}?__call=search.getResults&_format=json&_marker=0&api_version=4&ctx=web6dot0&q={}&p=1&n={n}", enc(q));
    let v = get_json(&url)?;
    let list = v["results"].as_array().map(|a| a.iter().filter_map(parse_song).collect()).unwrap_or_default();
    Ok(list)
}

/// Popular / trending songs for Discover.
pub fn trending_songs() -> Result<Vec<WebTrack>, String> {
    search_songs("top hits", 25)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypts_jiosaavn_media_url() {
        // Exact vector returned by JioSaavn for "Blinding Lights" (The Weeknd)
        let enc = "ID2ieOjCrwfgWvL5sXl4B1ImC5QfbsDy8IXxuTNJ1oLbvDGDneZj5h25kdaKPCof228ruhJnw7PIr7uKBnaPmxw7tS9a8Gtq";
        let got = decrypt_media_url(enc, true).unwrap();
        assert_eq!(got, "https://aac.saavncdn.com/396/eca27e31e93211051fa0de18160ea825_320.mp4");
        let got160 = decrypt_media_url(enc, false).unwrap();
        assert_eq!(got160, "https://aac.saavncdn.com/396/eca27e31e93211051fa0de18160ea825_160.mp4");
    }

    #[test]
    fn parses_song_and_rejects_short_clips() {
        let row = serde_json::json!({
            "id": "pizXlfUB",
            "title": "Blinding Lights &amp; More",
            "subtitle": "The Weeknd - The Highlights",
            "image": "https://c.saavncdn.com/396/cover-150x150.jpg",
            "play_count": "123456",
            "perma_url": "https://www.jiosaavn.com/song/blinding-lights/abc",
            "more_info": {
                "album": "The Highlights",
                "duration": "204",
                "320kbps": "true",
                "encrypted_media_url": "ID2ieOjCrwfgWvL5sXl4B1ImC5QfbsDy8IXxuTNJ1oLbvDGDneZj5h25kdaKPCof228ruhJnw7PIr7uKBnaPmxw7tS9a8Gtq",
                "artistMap": { "primary_artists": [{ "name": "The Weeknd" }] }
            }
        });
        let t = parse_song(&row).unwrap();
        assert_eq!(t.id, "saavn:pizXlfUB");
        assert_eq!(t.source, "saavn");
        assert_eq!(t.title, "Blinding Lights & More");
        assert_eq!(t.artist, "The Weeknd");
        assert_eq!(t.duration, 204.0);
        assert_eq!(t.art.as_deref(), Some("https://c.saavncdn.com/396/cover-500x500.jpg"));
        assert!(t.stream.ends_with("_320.mp4"));
        assert!(!t.preview && t.downloadable);

        let mut short = row;
        short["more_info"]["duration"] = serde_json::json!("30");
        assert!(parse_song(&short).is_none());
    }

    #[test]
    #[ignore]
    fn live_search_returns_full_tracks() {
        let tracks = search_songs("Blinding Lights The Weeknd", 5).unwrap();
        assert!(!tracks.is_empty());
        assert!(tracks[0].stream.starts_with("https://aac.saavncdn.com/"));
        assert!(tracks[0].duration > 150.0);
    }
}

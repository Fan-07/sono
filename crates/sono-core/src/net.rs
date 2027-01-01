//! Sono's own HTTPS (ureq + rustls), used for the online library on every system.
//!
//! One shared client keeps connections open between requests, so the second search on
//! Audius doesn't pay for a new connection and handshake: much like a streaming app keeps
//! one connection to its servers instead of dialing again for every request. Phones also
//! need this because they have no `curl` program to run. (The update check still uses
//! the system's `curl`.) Proxies set in the usual environment variables are used.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Once, OnceLock};
use std::time::Duration;

/// Offline mode: while it's on, nothing in here (or the update check) opens a connection.
static BLOCKED: AtomicBool = AtomicBool::new(ALWAYS_OFFLINE);

pub fn set_blocked(on: bool) {
    BLOCKED.store(on || ALWAYS_OFFLINE, Ordering::SeqCst);
}

/// Built as "Sono Offline", the app that never goes online (docs/offline-app.md): offline
/// mode is on from the very start and can't be turned off.
pub const ALWAYS_OFFLINE: bool = match option_env!("TAURI_SONO_OFFLINE") {
    Some(v) => matches!(v.as_bytes(), b"1"),
    None => false,
};

/// Whether offline mode is on.
pub fn blocked() -> bool {
    BLOCKED.load(Ordering::SeqCst)
}

/// What a request says instead of connecting while offline mode is on.
pub const BLOCKED_WHY: &str = "offline mode is on";

fn allowed() -> Result<(), String> {
    if blocked() { Err(BLOCKED_WHY.into()) } else { Ok(()) }
}

/// A download already on its way when offline mode is switched on stops too.
struct Stoppable<R>(R);

impl<R: Read> Read for Stoppable<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if blocked() {
            return Err(std::io::Error::other(BLOCKED_WHY));
        }
        self.0.read(buf)
    }
}

/// Pick the TLS crypto once, before the first connection.
fn tls() {
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        #[allow(deprecated)] // ring builds anywhere with just the NDK; aws-lc needs more tooling
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        tls();
        ureq::Agent::config_builder()
            .http_status_as_error(true)
            // a dead host is given up on quickly; a slow answer gets longer (per request)
            // no internet (or wifi that needs a login page): say so in seconds, not minutes
            .timeout_resolve(Some(Duration::from_secs(6)))
            .timeout_connect(Some(Duration::from_secs(6)))
            .max_idle_connections(24)
            .max_idle_connections_per_host(6)
            .max_idle_age(Duration::from_secs(90))
            .build()
            .into()
    })
}

fn host(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

fn request(url: &str, headers: &[&str], user_agent: &str, timeout: Duration) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let mut req = agent().get(url).header("User-Agent", user_agent);
    for h in headers {
        if let Some((k, v)) = h.split_once(':') {
            req = req.header(k.trim(), v.trim());
        }
    }
    req.config().timeout_global(Some(timeout)).build()
}

/// GET a page or API answer. `headers` are "Name: value" lines, like curl's -H.
pub fn get(url: &str, headers: &[&str], user_agent: &str) -> Result<Vec<u8>, String> {
    get_within(url, headers, user_agent, Duration::from_secs(25))
}

/// `get`, giving up after `timeout` (searches use a short one, so one slow library
/// doesn't hold up the rest).
pub fn get_within(url: &str, headers: &[&str], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    allowed()?;
    let mut res = request(url, headers, user_agent, timeout).call().map_err(|e| why(url, &e))?;
    res.body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| why(url, &e))
}

fn why(url: &str, e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => format!("{} took too long to answer", host(url)),
        ureq::Error::StatusCode(code) => format!("{} answered with an error ({code})", host(url)),
        _ => format!("couldn't reach {}", host(url)),
    }
}

/// Start downloading `url` and hand back the body as it arrives, with its size when the
/// server says. Reading it reads the network: the player starts on the first bytes.
pub fn open(url: &str, user_agent: &str) -> Result<(Box<dyn Read + Send>, Option<u64>), String> {
    allowed()?;
    let res = request(url, &[], user_agent, Duration::from_secs(900)).call().map_err(|e| why(url, &e))?;
    let len = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    Ok((Box::new(Stoppable(res.into_body().into_reader())), len))
}

/// An answer that's read from the middle on (see `open_from`).
pub struct Part {
    pub body: Box<dyn Read + Send>,
    /// It starts where it was asked to. (Servers that can't do that start at the beginning.)
    pub ranged: bool,
    /// How big the whole thing is, when the server says.
    pub len: Option<u64>,
    /// Where it was in the end, after any redirects.
    pub url: String,
    pub content_type: String,
}

/// `open`, starting `from` bytes in, for something long. It may take hours to read (a mix
/// that's paused, a radio station), so only a server that goes quiet is given up on.
pub fn open_from(url: &str, from: u64, user_agent: &str) -> Result<Part, String> {
    use ureq::ResponseExt;
    allowed()?;
    let res = agent()
        .get(url)
        .header("User-Agent", user_agent)
        .header("Range", format!("bytes={from}-"))
        .config()
        .timeout_global(None)
        // (Audius takes up to twelve seconds to find a mix nobody asked for lately)
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|e| why(url, &e))?;
    let head = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let ranged = res.status().as_u16() == 206;
    let len = if ranged { head("content-range").rsplit('/').next().and_then(|n| n.trim().parse().ok()) } else { head("content-length").parse().ok() };
    Ok(Part { ranged, len, url: res.get_uri().to_string(), content_type: head("content-type"), body: Box::new(Stoppable(res.into_body().into_reader())) })
}

/// POST a JSON body and read the answer.
pub fn post_json(url: &str, body: &[u8], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    post_json_with(url, body, &[], user_agent, timeout)
}

/// POST a form, the way a web page sends one.
pub fn post_form(url: &str, fields: &[(&str, &str)], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let body = fields.iter().map(|(k, v)| format!("{k}={}", crate::online::enc(v))).collect::<Vec<_>>().join("&");
    post(url, body.as_bytes(), "application/x-www-form-urlencoded;charset=utf-8", &[], user_agent, timeout)
}

/// `post_json` with extra "Name: value" headers.
pub fn post_json_with(url: &str, body: &[u8], headers: &[&str], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    post(url, body, "application/json", headers, user_agent, timeout)
}

fn post(url: &str, body: &[u8], kind: &str, headers: &[&str], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    allowed()?;
    let mut req = agent().post(url).header("User-Agent", user_agent).header("Content-Type", kind).header("Accept", "application/json");
    for h in headers {
        if let Some((k, v)) = h.split_once(':') {
            req = req.header(k.trim(), v.trim());
        }
    }
    let mut res = req
        .config()
        .timeout_global(Some(timeout))
        .build()
        .send(body)
        .map_err(|e| why(url, &e))?;
    res.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().map_err(|e| why(url, &e))
}

/// Download `url` into the file `to` (the caller picks a temporary name and renames it).
pub fn download(url: &str, to: &Path, user_agent: &str) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..3 {
        match download_once(url, to, user_agent) {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Fetch a byte range (`bytes=start-end`) without erroring on 206/416, returning
/// `(status_code, total_length_from_content_range, body)`.
pub fn get_range(url: &str, start: u64, end: u64, user_agent: &str, timeout: Duration) -> Result<(u16, Option<u64>, Vec<u8>), String> {
    get_range_with(url, start, end, &[], user_agent, timeout)
}

/// Same as `get_range`, sending extra `"Name: value"` headers (used to match the
/// InnerTube client's `Origin`/`Referer` on googlevideo media fetches).
pub fn get_range_with(url: &str, start: u64, end: u64, headers: &[&str], user_agent: &str, timeout: Duration) -> Result<(u16, Option<u64>, Vec<u8>), String> {
    allowed()?;
    let range = format!("bytes={start}-{end}");
    let mut req = agent().get(url).header("User-Agent", user_agent).header("Range", &range);
    for h in headers {
        if let Some((k, v)) = h.split_once(':') {
            req = req.header(k.trim(), v.trim());
        }
    }
    let mut res = req
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .call()
        .map_err(|e| why(url, &e))?;
    let status = res.status().as_u16();
    let total = res
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.rsplit_once('/'))
        .and_then(|(_, t)| t.trim().parse::<u64>().ok());
    let body = if status == 206 || status == 200 {
        res.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().map_err(|e| why(url, &e))?
    } else {
        Vec::new()
    };
    Ok((status, total, body))
}

fn download_once(url: &str, to: &Path, user_agent: &str) -> Result<(), String> {
    let (mut body, _) = open(url, user_agent)?;
    let mut file = std::fs::File::create(to).map_err(|e| format!("couldn't save the song ({e})"))?;
    std::io::copy(&mut body, &mut file).map_err(|_| "the download stopped halfway".to_string())?;
    Ok(())
}

/// Where `url` ends up after following its redirects.
pub fn final_url(url: &str, user_agent: &str) -> Result<String, String> {
    use ureq::ResponseExt;
    allowed()?;
    let res = agent()
        .head(url)
        .header("User-Agent", user_agent)
        .config()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .call()
        .map_err(|e| why(url, &e))?;
    Ok(res.get_uri().to_string())
}

/// Whether `url` is there, without downloading it. Redirects aren't followed: GitHub answers
/// a release download with a redirect when the file exists, and "not found" when it doesn't.
pub fn exists(url: &str, user_agent: &str) -> bool {
    if blocked() {
        return false;
    }
    tls();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    agent
        .head(url)
        .header("User-Agent", user_agent)
        .call()
        .is_ok_and(|r| r.status().is_success() || r.status().is_redirection())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    // one test, because the switch is shared by the whole program
    #[test]
    fn offline_mode_never_opens_a_connection() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let url = format!("http://{}/song.mp3", l.local_addr().unwrap());
        let quick = Duration::from_millis(500);
        set_blocked(true);
        assert_eq!(get(&url, &[], "t"), Err(BLOCKED_WHY.to_string()));
        assert_eq!(post_json(&url, b"{}", "t", quick), Err(BLOCKED_WHY.to_string()));
        assert_eq!(final_url(&url, "t"), Err(BLOCKED_WHY.to_string()));
        assert!(open(&url, "t").is_err());
        assert!(!exists(&url, "t"));
        assert!(!crate::reach::online(quick));
        assert!(crate::update::latest_version().is_err());
        assert!(Stoppable(&b"halfway"[..]).read(&mut [0; 4]).is_err(), "a running download stops");
        assert!(l.accept().is_err(), "nobody knocked");
        set_blocked(false);
        if ALWAYS_OFFLINE {
            assert!(get(&url, &[], "t").is_err() && l.accept().is_err(), "Sono Offline can't be talked out of it");
            return;
        }
        assert!(Stoppable(&b"halfway"[..]).read(&mut [0; 4]).is_ok());
    }
}

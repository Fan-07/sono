//! Sono's own HTTPS (ureq + rustls), used for the online library on every system.
//!
//! One shared client keeps connections open between requests, so the second search on
//! Audius doesn't pay for a new connection and handshake: much like a streaming app keeps
//! one connection to its servers instead of dialing again for every request. Phones also
//! need this because they have no `curl` program to run. (The update check still uses
//! the system's `curl`.) Proxies set in the usual environment variables are used.

use std::io::Read;
use std::path::Path;
use std::sync::{Once, OnceLock};
use std::time::Duration;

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
    let res = request(url, &[], user_agent, Duration::from_secs(900)).call().map_err(|e| why(url, &e))?;
    let len = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    Ok((Box::new(res.into_body().into_reader()), len))
}

/// POST a JSON body and read the answer.
pub fn post_json(url: &str, body: &[u8], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    post_json_with(url, body, &[], user_agent, timeout)
}

/// `post_json` with extra "Name: value" headers.
pub fn post_json_with(url: &str, body: &[u8], headers: &[&str], user_agent: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut req = agent().post(url).header("User-Agent", user_agent).header("Content-Type", "application/json").header("Accept", "application/json");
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

fn download_once(url: &str, to: &Path, user_agent: &str) -> Result<(), String> {
    let (mut body, _) = open(url, user_agent)?;
    let mut file = std::fs::File::create(to).map_err(|e| format!("couldn't save the song ({e})"))?;
    std::io::copy(&mut body, &mut file).map_err(|_| "the download stopped halfway".to_string())?;
    Ok(())
}

/// Where `url` ends up after following its redirects.
pub fn final_url(url: &str, user_agent: &str) -> Result<String, String> {
    use ureq::ResponseExt;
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

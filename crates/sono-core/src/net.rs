//! The web on phones. Android and iOS have no `curl` program to run, so there Sono talks
//! HTTPS itself (ureq + rustls). Desktops keep using the system's `curl`, as before.

use std::io::Read;
use std::path::Path;
use std::sync::Once;
use std::time::Duration;

/// Pick the TLS crypto once, before the first connection.
fn tls() {
    static PROVIDER: Once = Once::new();
    PROVIDER.call_once(|| {
        #[allow(deprecated)] // ring builds anywhere with just the NDK; aws-lc needs more tooling
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn agent(timeout: Duration) -> ureq::Agent {
    tls();
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        // no internet (or wifi that needs a login page): say so in seconds, not minutes
        .timeout_resolve(Some(Duration::from_secs(6)))
        .timeout_connect(Some(Duration::from_secs(8)))
        .http_status_as_error(true)
        .build()
        .into()
}

fn host(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

/// GET a page or API answer. `headers` are "Name: value" lines, like curl's -H.
pub fn get(url: &str, headers: &[&str], user_agent: &str) -> Result<Vec<u8>, String> {
    let mut req = agent(Duration::from_secs(25)).get(url).header("User-Agent", user_agent);
    for h in headers {
        if let Some((k, v)) = h.split_once(':') {
            req = req.header(k.trim(), v.trim());
        }
    }
    let mut res = req.call().map_err(|_| format!("couldn't reach {}", host(url)))?;
    res.body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| format!("couldn't reach {}", host(url)))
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
    let res = agent(Duration::from_secs(600))
        .get(url)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|_| format!("couldn't reach {}", host(url)))?;
    let mut file = std::fs::File::create(to).map_err(|e| format!("couldn't save the song ({e})"))?;
    let mut body = res.into_body().into_reader();
    std::io::copy(&mut body.by_ref(), &mut file).map_err(|_| "the download stopped halfway".to_string())?;
    Ok(())
}

/// Where `url` ends up after following its redirects.
pub fn final_url(url: &str, user_agent: &str) -> Result<String, String> {
    use ureq::ResponseExt;
    let res = agent(Duration::from_secs(15))
        .head(url)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|_| format!("couldn't reach {}", host(url)))?;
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


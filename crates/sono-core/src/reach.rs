//! Is the internet there? A quick, quiet check so Sono can tell "you're offline" apart from
//! "that library is down", skip songs it can't fetch without waiting on each one, and notice
//! when the connection comes back.
//!
//! The check opens a plain connection (no request is sent) to a few of the hosts Sono talks
//! to anyway, all at once, and is happy with the first that answers. If the system routes
//! the web through a proxy (`HTTPS_PROXY` and friends, which `curl` follows too), the proxy
//! is what gets checked, since that's the only door out.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::Duration;

/// Hosts Sono uses anyway, so the check never tells anyone new that Sono is running.
pub const HOSTS: &[&str] = &["api.audius.co:443", "archive.org:443", "github.com:443"];

/// Whether the internet looks reachable, answered within `timeout`.
pub fn online(timeout: Duration) -> bool {
    match proxy_from_env(|k| std::env::var(k).ok()) {
        Some(proxy) => reachable(&[proxy.as_str()], timeout),
        None => reachable(HOSTS, timeout),
    }
}

/// Whether any of `targets` ("host:port") accepts a connection within `timeout`. Each is
/// tried on its own thread; looking up a name can hang on a broken network and can't be
/// given a deadline any other way, so a thread that's still stuck is simply left behind.
pub fn reachable(targets: &[&str], timeout: Duration) -> bool {
    if targets.is_empty() {
        return false;
    }
    let (tx, rx) = mpsc::channel();
    for t in targets {
        let tx = tx.clone();
        let target = t.to_string();
        // (a thread that can't start just never answers; the others still can)
        let _ = std::thread::Builder::new()
            .name("sono-reach".into())
            .spawn(move || {
                let ok = target
                    .to_socket_addrs()
                    .ok()
                    .into_iter()
                    .flatten()
                    .any(|a| TcpStream::connect_timeout(&a, timeout).is_ok());
                let _ = tx.send(ok);
            });
    }
    drop(tx);
    let deadline = std::time::Instant::now() + timeout;
    for _ in 0..targets.len() {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(true) => return true,
            Ok(false) => {}
            Err(_) => return false,
        }
    }
    false
}

/// The proxy `curl` would use for https, as "host:port", read through `var` (the
/// environment, or a stand-in in tests).
pub fn proxy_from_env(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    let raw = ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"]
        .iter()
        .find_map(|k| var(k).filter(|v| !v.trim().is_empty()))?;
    proxy_host_port(&raw)
}

/// "http://user:pw@proxy.lan:3128/" -> "proxy.lan:3128". A missing port means curl's
/// default, 1080, which `curl` uses for every proxy kind it reads from the environment.
pub fn proxy_host_port(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    let hostport = rest.split('/').next()?.trim();
    if hostport.is_empty() {
        return None;
    }
    // [::1]:8080, or a bare host
    let has_port = if hostport.starts_with('[') {
        hostport.contains("]:")
    } else {
        hostport.contains(':')
    };
    Some(if has_port {
        hostport.to_string()
    } else {
        format!("{hostport}:1080")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn a_listening_port_counts_as_reachable() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        assert!(reachable(&[addr.as_str()], Duration::from_secs(2)));
    }

    #[test]
    fn one_good_target_is_enough() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let good = l.local_addr().unwrap().to_string();
        // a port nothing listens on: bind one, note it, close it
        let dead = {
            let d = TcpListener::bind("127.0.0.1:0").unwrap();
            d.local_addr().unwrap().to_string()
        };
        assert!(reachable(
            &[dead.as_str(), good.as_str()],
            Duration::from_secs(2)
        ));
        assert!(!reachable(&[dead.as_str()], Duration::from_secs(2)));
    }

    #[test]
    fn nothing_to_try_is_offline() {
        assert!(!reachable(&[], Duration::from_millis(50)));
        assert!(!reachable(&["not a host"], Duration::from_millis(500)));
    }

    #[test]
    fn reads_proxies_like_curl() {
        assert_eq!(
            proxy_host_port("http://proxy.lan:3128").as_deref(),
            Some("proxy.lan:3128")
        );
        assert_eq!(
            proxy_host_port("http://me:secret@proxy.lan:3128/").as_deref(),
            Some("proxy.lan:3128")
        );
        assert_eq!(
            proxy_host_port("socks5h://10.0.0.1").as_deref(),
            Some("10.0.0.1:1080")
        );
        assert_eq!(
            proxy_host_port("proxy.lan:8080").as_deref(),
            Some("proxy.lan:8080")
        );
        assert_eq!(
            proxy_host_port("http://[::1]:9000").as_deref(),
            Some("[::1]:9000")
        );
        assert_eq!(proxy_host_port("http://"), None);

        let env = |k: &str| match k {
            "HTTPS_PROXY" => Some("http://p:1".to_string()),
            "https_proxy" => Some("  ".to_string()),
            _ => None,
        };
        assert_eq!(
            proxy_from_env(env).as_deref(),
            Some("p:1"),
            "blank values are skipped"
        );
        assert_eq!(proxy_from_env(|_| None), None);
    }
}

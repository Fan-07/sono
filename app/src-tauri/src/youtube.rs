//! A page for YouTube's own player to sit in.
//!
//! YouTube's player only works on a page that says where it is (it answers "error 153"
//! otherwise). On Windows and Android, Sono's window counts as such a page. On Linux and Mac it
//! has an address of its own kind (`tauri://`), which browsers keep to themselves. So there
//! Sono hands out one tiny page to its own window, from this computer to this computer: the
//! player, and passing on what it and Sono say to each other. Nothing else is served, and
//! nothing outside this computer can reach it.

use std::sync::OnceLock;

/// The page's address, without the video. None where the player can sit in the window itself.
#[tauri::command]
pub fn youtube_page() -> Option<String> {
    static PAGE: OnceLock<Option<String>> = OnceLock::new();
    if !cfg!(any(target_os = "linux", target_os = "macos")) {
        return None;
    }
    PAGE.get_or_init(|| serve().ok()).clone()
}

const HTML: &str = r#"<!doctype html><meta charset="utf-8"><meta name="referrer" content="strict-origin-when-cross-origin">
<style>html,body{margin:0;height:100%;background:#000;overflow:hidden}iframe{display:block;border:0;width:100%;height:100%}</style>
<iframe id="player" title="YouTube" allow="autoplay; encrypted-media; fullscreen" allowfullscreen></iframe>
<script>
const YT = "https://www.youtube.com", frame = document.getElementById("player");
addEventListener("message", (e) => {
  if (e.source === frame.contentWindow && e.origin === YT) parent.postMessage(e.data, "*");
  else if (e.source === parent) frame.contentWindow.postMessage(e.data, YT);
});
const id = new URLSearchParams(location.search).get("v") || "";
if (/^[\w-]{11}$/.test(id)) frame.src = YT + "/embed/" + id + "?enablejsapi=1&autoplay=1&playsinline=1&rel=0&origin=" + encodeURIComponent(location.origin);
</script>"#;

fn serve() -> std::io::Result<String> {
    use std::io::{BufRead, BufReader, Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    let host = l.local_addr()?.to_string();
    let page = format!("http://{host}/youtube");
    std::thread::Builder::new().name("sono-youtube".into()).spawn(move || {
        for c in l.incoming().flatten() {
            let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            let _ = c.set_write_timeout(Some(std::time::Duration::from_secs(3)));
            let mut lines = BufReader::new((&c).take(16 * 1024)).lines().map_while(Result::ok).take_while(|l| !l.is_empty());
            let first = lines.next().unwrap_or_default();
            // (read to the end of the question, or hanging up would cut the answer off. And only
            // for who asked by this very address: other sites can point a name of theirs here)
            let named = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string()))).filter(|(k, v)| k == "host" && *v == host).count() > 0;
            let ok = named && first.starts_with("GET /youtube");
            let (status, body) = if ok { ("200 OK", HTML) } else { ("404 Not Found", "") };
            let _ = write!(
                &c,
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    })?;
    Ok(page)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    #[test]
    fn hands_out_its_one_page() {
        let page = super::serve().unwrap();
        let at = page.strip_prefix("http://").unwrap().strip_suffix("/youtube").unwrap();
        let ask = |path: &str, host: &str| {
            let mut c = std::net::TcpStream::connect(at).unwrap();
            write!(c, "GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n\r\n").unwrap();
            let mut got = String::new();
            c.read_to_string(&mut got).unwrap();
            got
        };
        let got = ask("/youtube?v=jfKfPfyJRdk", at);
        assert!(got.starts_with("HTTP/1.1 200") && got.ends_with("</script>"));
        assert!(ask("/etc/passwd", at).starts_with("HTTP/1.1 404"));
        assert!(ask("/youtube", "evil.example").starts_with("HTTP/1.1 404"));
    }
}

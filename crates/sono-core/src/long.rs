//! Long things: an hour's lofi mix, a whole concert, a radio station.
//!
//! A song is unpacked whole and kept in memory while it plays. That's over a gigabyte for an
//! hour of music, and a radio station never ends, so these are played a stretch at a time:
//! `feed` keeps the next minute and a half ready, lets go of what was heard, and goes
//! elsewhere in the file when someone jumps. Online ones aren't downloaded first either:
//! `Web` reads just the part that's needed.

use std::io::{Error, ErrorKind, Read, Result as IoResult, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

use crate::audio::{Forward, Reader};
use crate::engine::{Feed, Room};
use crate::net;

/// From this many seconds on, something counts as long.
pub const LONG: f64 = 15.0 * 60.0;

/// What a radio station's address starts with, in a song's `stream`: what follows is the real
/// one. A station can be played, but there's no downloading something that never ends, and
/// this way nothing tries.
pub const LIVE_PREFIX: &str = "radio:";

pub fn is_live(url: &str) -> bool {
    url.starts_with(LIVE_PREFIX)
}

/// Something to decode, and the ending its name has (or would have).
pub type Source = (Box<dyn MediaSource>, Option<String>);

/// A file on this device.
pub fn file(path: &Path) -> Result<Source, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((Box::new(f), path.extension().map(|e| e.to_string_lossy().into_owned())))
}

/// Something online.
pub fn web(url: &str, user_agent: &'static str) -> Result<Source, String> {
    let live = url.strip_prefix(LIVE_PREFIX);
    let url = match live {
        Some(u) => u.to_string(),
        None => crate::sources::resolve_url(url)?,
    };
    let part = net::open_from(&url, 0, user_agent)?;
    let ext = ending(&part.content_type, &part.url);
    if live.is_some() {
        return Ok((Box::new(Forward::new(part.body)), ext));
    }
    let ranged = part.ranged && part.len.is_some();
    Ok((Box::new(Web { first: url, url: part.url, user_agent, pos: 0, len: part.len, ranged, body: Mutex::new(Some(part.body)) }), ext))
}

/// The usual file ending for what a server says it's sending.
fn ending(content_type: &str, url: &str) -> Option<String> {
    let kind = content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let known = match kind.as_str() {
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/aac" | "audio/aacp" | "audio/x-aac" => "aac",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/ogg" | "application/ogg" => "ogg",
        "audio/flac" | "audio/x-flac" => "flac",
        _ => "",
    };
    if !known.is_empty() {
        return Some(known.into());
    }
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?;
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| crate::audio::EXTENSIONS.contains(&e.as_str()))
}

/// A file on a server that can be read from any point. A connection that drops (a mix that
/// was paused for an hour, a phone that changed networks) is made again from the same spot.
struct Web {
    /// The address it was asked for at, and the one that led to. Some lead somewhere that only
    /// works for a while.
    first: String,
    url: String,
    user_agent: &'static str,
    pos: u64,
    /// None if the server doesn't say.
    len: Option<u64>,
    /// Whether the server can start from the middle. Some of Audius's only ever start from the
    /// top; getting back to a spot there means passing over everything before it.
    ranged: bool,
    body: Mutex<Option<Box<dyn Read + Send>>>,
}

impl Web {
    fn connect(&mut self) -> Result<Box<dyn Read + Send>, String> {
        let (pos, ranged) = (self.pos, self.ranged);
        let ok = |mut p: net::Part| {
            if p.ranged || pos == 0 {
                return Ok(p);
            }
            let lost = || "the server lost its place".to_string();
            if ranged || std::io::copy(&mut (&mut p.body).take(pos), &mut std::io::sink()).map_err(|e| e.to_string())? < pos {
                return Err(lost());
            }
            Ok(p)
        };
        let part = net::open_from(&self.url, self.pos, self.user_agent)
            .and_then(ok)
            .or_else(|_| net::open_from(&self.first, self.pos, self.user_agent).and_then(ok))?;
        self.url = part.url;
        Ok(part.body)
    }
}

impl Read for Web {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        if self.len.is_some_and(|len| self.pos >= len) || buf.is_empty() {
            return Ok(0);
        }
        let mut last = String::from("the connection stopped");
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(400 * attempt));
            }
            if net::blocked() {
                return Err(Error::other(net::BLOCKED_WHY));
            }
            let mut body = match self.body.get_mut().ok().and_then(Option::take) {
                Some(b) => b,
                None => match self.connect() {
                    Ok(b) => b,
                    Err(e) => {
                        last = e;
                        continue;
                    }
                },
            };
            match body.read(buf) {
                Ok(n) if n > 0 => {
                    self.pos += n as u64;
                    self.body = Mutex::new(Some(body));
                    return Ok(n);
                }
                // (nothing, and there should have been: it ended early)
                Ok(_) if self.len.is_none() => return Ok(0),
                Ok(_) => {}
                Err(e) => last = e.to_string(),
            }
        }
        Err(Error::new(ErrorKind::ConnectionAborted, last))
    }
}

impl Seek for Web {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.len.and_then(|len| len.checked_add_signed(n)),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        };
        let to = to.ok_or_else(|| Error::new(ErrorKind::InvalidInput, "before the start"))?;
        if to != self.pos {
            if !self.ranged {
                return Err(Error::new(ErrorKind::Unsupported, "only plays from the top"));
            }
            self.pos = to;
            self.body = Mutex::new(None);
        }
        Ok(to)
    }
}

impl MediaSource for Web {
    fn is_seekable(&self) -> bool {
        self.ranged
    }
    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

/// How long a radio station may sit paused before Sono hangs up. Playing on calls it again,
/// so it carries on live instead of where the server lost patience.
const HANG_UP: Duration = Duration::from_secs(20);

/// Play something long into `feed`, for as long as it's wanted (so: on its own thread).
/// `ready` is told once there's enough to start with, or why there never will be.
pub fn feed(mut feed: Feed, live: bool, open: impl Fn() -> Result<Source, String>, ready: impl FnOnce(Result<(), String>)) {
    let mut ready = Some(ready);
    let mut buf = Vec::new();
    let mut fails = 0u32;
    // where someone jumped to, for a file that has to be opened again to get there
    let mut target = 0.0f64;
    'open: loop {
        if fails > 0 {
            // (a station that's gone is tried a few times, less and less often)
            let until = Instant::now() + Duration::from_secs(u64::from(fails.min(6)) * 2 - 1);
            while Instant::now() < until {
                if feed.abandoned() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let mut song = match open().and_then(|(src, ext)| Reader::open(src, ext.as_deref())) {
            Ok(s) => s,
            Err(e) => {
                fails += 1;
                if let Some(ready) = ready.take() {
                    ready(Err(e.clone()));
                    return feed.cut_short(e);
                }
                if fails > 8 {
                    return feed.cut_short(e);
                }
                continue;
            }
        };
        if live {
            feed.reconnected();
        } else if fails > 0 || target > 0.0 {
            let from = if target > 0.0 { song.seek(target).unwrap_or(0.0) } else { 0.0 };
            feed.jump(target, from);
        }
        let mut idle: Option<Instant> = None;
        loop {
            match feed.room() {
                Room::Gone => return,
                Room::Enough => {
                    if live && idle.get_or_insert_with(Instant::now).elapsed() > HANG_UP {
                        drop(song);
                        while feed.room() == Room::Enough {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        continue 'open;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                }
                Room::From(to) => {
                    // (some files only find their feet a little earlier)
                    match [0.0, 1.0, 4.0].iter().find_map(|back| song.seek((to - back).max(0.0)).ok()) {
                        Some(from) => feed.jump(to, from),
                        None => {
                            // it can't go there by itself: from the top, up to there
                            target = to;
                            feed.jump(to, 0.0);
                            continue 'open;
                        }
                    }
                    continue;
                }
                Room::More => idle = None,
            }
            match song.next(&mut buf) {
                Ok(Some((rate, ch))) => {
                    if feed.push(rate, ch, &buf).is_err() {
                        return feed.cut_short("couldn't play that".into());
                    }
                    fails = 0;
                    if feed.buffered() >= 1.5
                        && let Some(ready) = ready.take()
                    {
                        ready(Ok(()));
                    }
                }
                // a station doesn't end: the connection did
                Ok(None) | Err(_) if live => {
                    fails += 1;
                    if fails > 8 {
                        return feed.cut_short("the station stopped".into());
                    }
                    continue 'open;
                }
                Ok(None) => {
                    feed.end();
                    if let Some(ready) = ready.take() {
                        ready(if feed.buffered() > 0.0 { Ok(()) } else { Err("contains no audio".into()) });
                    }
                }
                Err(e) => {
                    if let Some(ready) = ready.take() {
                        ready(Err(e.clone()));
                        return feed.cut_short(e);
                    }
                    feed.cut_short(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A second of sound per second, each one its own steady level, as a WAV.
    fn steps(secs: usize) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let spec = hound::WavSpec { channels: 1, sample_rate: 8000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::new(&mut out, spec).unwrap();
        for i in 0..secs * 8000 {
            w.write_sample((i / 8000) as i16).unwrap();
        }
        w.finalize().unwrap();
        out.into_inner()
    }

    /// A tiny web server. It hangs up after `at_most` bytes of every answer.
    fn serve(data: Vec<u8>, at_most: usize, asked: Arc<AtomicUsize>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mix.wav", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                asked.fetch_add(1, Ordering::SeqCst);
                let _ = answer(c, &data, at_most);
            }
        });
        url
    }
    fn answer(mut c: TcpStream, data: &[u8], at_most: usize) -> IoResult<()> {
        let mut req = Vec::new();
        let mut b = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = c.read(&mut b)?;
            if n == 0 {
                return Ok(());
            }
            req.extend_from_slice(&b[..n]);
        }
        let req = String::from_utf8_lossy(&req).to_ascii_lowercase();
        let from: usize = req.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        let body = &data[from.min(data.len())..];
        write!(
            c,
            "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n",
            body.len(),
            data.len() - 1,
            data.len()
        )?;
        c.write_all(&body[..body.len().min(at_most)])
    }

    #[test]
    fn a_dropped_connection_carries_on_from_the_same_spot() {
        if net::ALWAYS_OFFLINE {
            return;
        }
        let data = steps(20);
        let asked = Arc::new(AtomicUsize::new(0));
        let url = serve(data.clone(), 100_000, asked.clone());
        let (mut src, ext) = web(&url, "t").unwrap();
        assert_eq!(ext.as_deref(), Some("wav"));
        assert!(src.is_seekable());
        let mut got = Vec::new();
        src.read_to_end(&mut got).unwrap();
        assert_eq!(got, data);
        assert!(asked.load(Ordering::SeqCst) >= 4, "it hung up several times");
    }

    #[test]
    fn a_server_that_only_starts_from_the_top_is_read_past_what_was_heard() {
        if net::ALWAYS_OFFLINE {
            return;
        }
        let data = steps(20);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mix", l.local_addr().unwrap());
        let all = data.clone();
        std::thread::spawn(move || {
            // (it hangs up halfway, the first time)
            for (c, upto) in l.incoming().flatten().zip([all.len() / 2, all.len()]) {
                let _ = whole(c, &all, upto);
            }
        });
        let (mut src, _) = web(&url, "t").unwrap();
        assert!(!src.is_seekable());
        let mut got = Vec::new();
        src.read_to_end(&mut got).unwrap();
        assert!(got == data, "{} of {}", got.len(), data.len());
    }
    fn whole(mut c: TcpStream, data: &[u8], upto: usize) -> IoResult<()> {
        let mut req = Vec::new();
        let mut b = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = c.read(&mut b)?;
            if n == 0 {
                return Ok(());
            }
            req.extend_from_slice(&b[..n]);
        }
        // (in pieces, without saying how much is coming, like Audius)
        write!(c, "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")?;
        for piece in data[..upto].chunks(9000) {
            write!(c, "{:x}\r\n", piece.len())?;
            c.write_all(piece)?;
            c.write_all(b"\r\n")?;
        }
        if upto == data.len() { c.write_all(b"0\r\n\r\n") } else { Ok(()) }
    }

    #[test]
    fn a_mix_online_is_jumped_in_without_reading_it_all() {
        if net::ALWAYS_OFFLINE {
            return;
        }
        let url = serve(steps(600), 400_000, Arc::default());
        let (src, ext) = web(&url, "t").unwrap();
        let mut r = Reader::open(src, ext.as_deref()).unwrap();
        assert!((r.duration.unwrap() - 600.0).abs() < 0.01);
        let mut buf = Vec::new();
        for to in [431.5, 12.25] {
            let from = r.seek(to).unwrap();
            assert!((from - to).abs() < 0.5, "{from} for {to}");
            assert_eq!(r.next(&mut buf).unwrap(), Some((8000, 1)));
            assert_eq!((buf[0] * 32768.0).round(), from.floor() as f32);
        }
    }

    #[test]
    fn knows_what_a_server_sends() {
        assert_eq!(ending("audio/aacp; charset=x", "http://x/live").as_deref(), Some("aac"));
        assert_eq!(ending("application/octet-stream", "https://x/a/b.MP3?k=1.txt").as_deref(), Some("mp3"));
        assert_eq!(ending("", "https://x/stream"), None);
    }
}

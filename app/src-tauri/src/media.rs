//! System media controls: media keys, the Linux MPRIS widgets (GNOME, KDE, waybar, playerctl…)
//! and the Windows media overlay. They drive the same playback code as the app's own buttons.

use std::path::PathBuf;
use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{go_next, go_prev};
use crate::state::{self, AppState};

/// Start the media-controls thread. If the OS has no media service (or another Sono already
/// owns it) the app just carries on without.
pub fn spawn(app: AppHandle) {
    // the window handle is only needed on Windows; carried as a number so it can cross threads
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as usize);
    #[cfg(not(windows))]
    let hwnd: Option<usize> = None;

    let _ = std::thread::Builder::new().name("sono-media".into()).spawn(move || {
        let config = PlatformConfig {
            dbus_name: "sono",
            display_name: "Sono",
            hwnd: hwnd.map(|h| h as *mut std::ffi::c_void),
        };
        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("sono: media controls unavailable: {e:?}");
                return;
            }
        };
        let handler_app = app.clone();
        if let Err(e) = controls.attach(move |event| handle(&handler_app, event)) {
            eprintln!("sono: media controls unavailable: {e:?}");
            return;
        }
        run(&app, &mut controls);
    });
}

fn handle(app: &AppHandle, event: MediaControlEvent) {
    let st = app.state::<AppState>();
    let Ok(engine) = st.engine() else { return };
    match event {
        MediaControlEvent::Play => {
            if crate::state::play_or_start(app, &engine) {
                engine.play();
            }
        }
        MediaControlEvent::Pause | MediaControlEvent::Stop => engine.pause(),
        MediaControlEvent::Toggle => {
            if crate::state::play_or_start(app, &engine) {
                engine.toggle();
            }
        }
        MediaControlEvent::Next | MediaControlEvent::Previous => {
            // decoding can take a moment; don't hold up the OS's media service while it does
            let app = app.clone();
            let next = matches!(event, MediaControlEvent::Next);
            std::thread::spawn(move || {
                let r = if next { go_next(&app) } else { go_prev(&app) };
                if let Err(e) = r {
                    let _ = app.emit("sono://toast", e);
                }
            });
            return;
        }
        MediaControlEvent::Seek(dir) => engine.seek_to(nudge(engine.position(), dir, 10.0)),
        MediaControlEvent::SeekBy(dir, by) => engine.seek_to(nudge(engine.position(), dir, by.as_secs_f64())),
        MediaControlEvent::SetPosition(MediaPosition(at)) => engine.seek_to(at.as_secs_f64()),
        MediaControlEvent::Raise => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        MediaControlEvent::Quit => app.exit(0),
        _ => return,
    }
    let _ = app.emit("sono://status", state::status(&st));
}

fn nudge(position: f64, dir: SeekDirection, by: f64) -> f64 {
    match dir {
        SeekDirection::Forward => position + by,
        SeekDirection::Backward => (position - by).max(0.0),
    }
}

/// Keep the OS told what's playing: metadata when the track changes, playback state when it's
/// paused/resumed or the position jumps, and the position once a second while playing (Linux
/// widgets ask for it rather than counting along).
fn run(app: &AppHandle, controls: &mut MediaControls) {
    let covers = app.path().app_cache_dir().ok().map(|d| d.join("now-playing"));
    let mut shown_track: Option<String> = None;
    let mut shown_cover: Option<PathBuf> = None;
    let mut shown_playing: Option<bool> = None;
    let mut expected = 0.0f64;
    let mut ticks = 0u32;
    let tick = Duration::from_millis(250);
    loop {
        std::thread::sleep(tick);
        let st = app.state::<AppState>();
        if st.engine_if_open().is_none() {
            continue;
        }
        let s = state::now(&st);
        let id = s.track.as_ref().map(|t| t.id.clone());

        if id != shown_track {
            shown_track = id;
            if let Some(old) = shown_cover.take() {
                let _ = std::fs::remove_file(old);
            }
            match &s.track {
                Some(t) => {
                    shown_cover = covers.as_ref().and_then(|dir| write_cover(dir, &t.id, &t.path));
                    let url = shown_cover.as_ref().map(|p| file_url(p));
                    let _ = controls.set_metadata(MediaMetadata {
                        title: Some(&t.title),
                        artist: Some(t.artist.as_str()).filter(|a| !a.is_empty()),
                        album: Some(t.album.as_str()).filter(|a| !a.is_empty()),
                        cover_url: url.as_deref(),
                        duration: (s.duration > 0.0).then(|| Duration::from_secs_f64(s.duration)),
                    });
                }
                None => {
                    let _ = controls.set_metadata(MediaMetadata::default());
                }
            }
            shown_playing = None; // resend the playback state for the new track
        }

        ticks = ticks.wrapping_add(1);
        let jumped = s.playing && (s.position - expected).abs() > 1.0;
        let refresh = s.playing && ticks.is_multiple_of(4);
        if shown_playing != Some(s.playing) || jumped || refresh {
            shown_playing = Some(s.playing);
            let progress = Some(MediaPosition(Duration::from_secs_f64(s.position.max(0.0))));
            let playback = match (&s.track, s.playing) {
                (None, _) => MediaPlayback::Stopped,
                (Some(_), true) => MediaPlayback::Playing { progress },
                (Some(_), false) => MediaPlayback::Paused { progress },
            };
            let _ = controls.set_playback(playback);
        }
        expected = s.position + if s.playing { tick.as_secs_f64() * s.speed } else { 0.0 };
    }
}

/// A small JPEG of the track's cover in the cache folder, for the OS to show.
fn write_cover(dir: &std::path::Path, id: &str, track: &std::path::Path) -> Option<PathBuf> {
    let jpeg = sono_core::library::cover_thumb(track, 512)?;
    std::fs::create_dir_all(dir).ok()?;
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
    let path = dir.join(format!("{safe}.jpg"));
    std::fs::write(&path, jpeg).ok()?;
    Some(path)
}

fn file_url(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = if s.starts_with('/') { s } else { format!("/{s}") };
    // spaces and other odd characters must be escaped in a URL
    let mut out = String::from("file://");
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_escaped() {
        assert_eq!(file_url(std::path::Path::new("/home/a b/c.jpg")), "file:///home/a%20b/c.jpg");
        assert_eq!(file_url(std::path::Path::new("C:\\Users\\x\\c.jpg")), "file:///C:/Users/x/c.jpg");
    }

    #[test]
    fn seeking_backwards_stops_at_zero() {
        assert_eq!(nudge(4.0, SeekDirection::Backward, 10.0), 0.0);
        assert_eq!(nudge(4.0, SeekDirection::Forward, 10.0), 14.0);
    }
}

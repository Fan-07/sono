#![cfg_attr(desktop, allow(dead_code))] // the phone side; its helpers are tested everywhere

//! Phones: the "now playing" notification, lock-screen controls and playing on with the
//! screen off. Android's side lives in gen/android (NowPlaying.kt); this keeps it told what's
//! playing and acts on its buttons (notification, lock screen, headset, calls and other apps
//! taking over, headphones unplugged), the same way the media keys do on desktops.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::commands::{go_next, go_prev};
use crate::state::{self, AppState};

/// What Android's side gets told.
#[derive(Serialize, Default, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct NowPlaying {
    /// None: nothing is playing, so no notification.
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    /// A cover picture in the cache folder.
    art: Option<PathBuf>,
    duration: f64,
    position: f64,
    speed: f64,
    playing: bool,
}

/// A button pressed on Android's side.
#[derive(Deserialize, Debug)]
struct Press {
    cmd: String,
    #[serde(default)]
    position: f64,
    /// "open": a song opened with Sono, or shared to it.
    #[serde(default)]
    uri: Option<String>,
}

/// A song opened with Sono that the interface hasn't picked up yet.
static OPENED: Mutex<Option<String>> = Mutex::new(None);

#[cfg(target_os = "android")]
struct Phone<R: Runtime>(tauri::plugin::PluginHandle<R>);

/// The plugin that connects to NowPlaying.kt.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("sono-phone")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin("io.github.fan07.sono", "PhonePlugin")?;
                app.manage(Phone(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// Start listening for buttons and keeping the notification up to date.
pub fn spawn(app: AppHandle) {
    #[cfg(target_os = "android")]
    {
        let Some(phone) = app.try_state::<Phone<tauri::Wry>>() else { return };
        let handler = app.clone();
        let channel = tauri::ipc::Channel::new(move |body: tauri::ipc::InvokeResponseBody| {
            if let Ok(p) = body.deserialize::<Press>() {
                press(&handler, p);
            }
            Ok(())
        });
        #[derive(Serialize)]
        struct Listen {
            channel: tauri::ipc::Channel,
        }
        if let Err(e) = phone.0.run_mobile_plugin::<serde_json::Value>("listen", Listen { channel }) {
            eprintln!("sono: no now-playing controls: {e}");
            return;
        }
    }
    let _ = std::thread::Builder::new().name("sono-now-playing".into()).spawn(move || run(&app));
}

fn press(app: &AppHandle, p: Press) {
    eprintln!("sono: button {}", p.cmd); // (shows in `adb logcat`, for the phone test)
    if p.cmd == "open" {
        // the interface may not be up yet (Sono was started by opening the song), so it's
        // kept until the interface asks; the event is for when it's already running
        *OPENED.lock().unwrap() = p.uri;
        let _ = app.emit("sono://opened", ());
        return;
    }
    let st = app.state::<AppState>();
    let Ok(engine) = st.engine() else { return };
    match p.cmd.as_str() {
        // (a song that never loaded, after a restore that couldn't open it, starts properly)
        "play" if crate::state::play_or_start(app, &engine) => engine.play(),
        "toggle" if crate::state::play_or_start(app, &engine) => engine.toggle(),
        "play" | "toggle" => {}
        "pause" => engine.pause(),
        // another app makes sound: out of its way, and back once it's done
        "fadeout" => {
            engine.fade_out(0.6);
            engine.duck(1.0, 0.0);
        }
        "fadein" if crate::state::play_or_start(app, &engine) => engine.fade_in(1.5),
        "fadein" => {}
        "duck" => engine.duck(0.2, 0.3),
        "unduck" => engine.duck(1.0, 1.0),
        "seek" => engine.seek_to(p.position.max(0.0)),
        "next" | "prev" => {
            // decoding can take a moment: not on Android's thread
            let app = app.clone();
            let next = p.cmd == "next";
            std::thread::spawn(move || {
                let r = if next { go_next(&app) } else { go_prev(&app) };
                if let Err(e) = r {
                    let _ = app.emit("sono://toast", e);
                }
            });
            return;
        }
        _ => return,
    }
    let _ = app.emit("sono://status", state::status(&st));
}

/// The song opened with Sono (a `content://` link), once.
#[tauri::command]
pub fn phone_take_opened() -> Option<String> {
    OPENED.lock().unwrap().take()
}

/// Colour behind the phone's status and navigation bars, and light or dark icons on them,
/// to match the theme.
#[tauri::command]
#[allow(unused_variables)]
pub fn phone_bars(app: AppHandle, background: String, dark: bool) {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        #[derive(Serialize)]
        struct Bars {
            background: String,
            dark: bool,
        }
        let _ = phone.0.run_mobile_plugin::<serde_json::Value>("bars", Bars { background, dark });
    }
}

/// Fullscreen visualizer on a phone: hide the bars and keep the screen on.
#[tauri::command]
#[allow(unused_variables)]
pub fn phone_immersive(app: AppHandle, on: bool) {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        #[derive(Serialize)]
        struct Immersive {
            on: bool,
        }
        let _ = phone.0.run_mobile_plugin::<serde_json::Value>("immersive", Immersive { on });
    }
}

/// Tell Android what's playing whenever that changes, and where in the song every few
/// seconds (the lock screen counts along by itself in between).
fn run(app: &AppHandle) {
    let covers = app.path().app_cache_dir().ok().map(|d| d.join("now-playing"));
    let mut shown = NowPlaying::default();
    let mut shown_track: Option<String> = None;
    let mut art: Option<PathBuf> = None;
    let mut ticks = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        ticks = ticks.wrapping_add(1);
        let st = app.state::<AppState>();
        if st.engine_if_open().is_none() {
            continue;
        }
        let s = state::now(&st);
        let id = s.track.as_ref().map(|t| t.id.clone());
        if id != shown_track {
            shown_track = id;
            if let Some(old) = art.take() {
                let _ = std::fs::remove_file(old);
            }
            art = match (&s.track, &covers) {
                (Some(t), Some(dir)) => write_cover(app, dir, &t.id, &t.album_id, &t.path),
                _ => None,
            };
        }
        let now = match &s.track {
            Some(t) => NowPlaying {
                title: Some(t.title.clone()),
                artist: Some(t.artist.clone()),
                album: Some(t.album.clone()),
                art: art.clone(),
                duration: s.duration,
                position: s.position,
                speed: s.speed,
                playing: s.playing,
            },
            None => NowPlaying::default(),
        };
        if needs_update(&shown, &now, ticks) {
            send(app, &now);
            shown = now;
        }
    }
}

/// Whether Android needs telling: something changed besides the position moving along, the
/// position jumped (a seek), or it's been 5 seconds.
fn needs_update(shown: &NowPlaying, now: &NowPlaying, ticks: u32) -> bool {
    let same = NowPlaying { position: shown.position, ..now.clone() } == *shown;
    if !same {
        return true;
    }
    let expected = shown.position + if shown.playing { 0.5 * shown.speed } else { 0.0 };
    (now.position - expected).abs() > 1.5 || (now.playing && ticks.is_multiple_of(10))
}

#[allow(unused_variables)]
fn send(app: &AppHandle, now: &NowPlaying) {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        let _ = phone.0.run_mobile_plugin::<serde_json::Value>("update", now.clone());
    }
}

/// The cover as a small JPEG in the cache, for the notification and the lock screen.
fn write_cover(app: &AppHandle, dir: &Path, id: &str, album_id: &str, track: &Path) -> Option<PathBuf> {
    let fetched = || {
        // online songs: the cover the app already fetched
        let url = crate::web::cover(app, album_id).flatten()?;
        let b64 = url.split_once("base64,")?.1;
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(b64).ok()
    };
    // (a downloaded song has its cover inside it: that shows on the lock screen offline too)
    let jpeg = if album_id.starts_with("web:") { fetched().or_else(|| sono_core::library::cover_thumb(track, 512))? } else { sono_core::library::cover_thumb(track, 512)? };
    std::fs::create_dir_all(dir).ok()?;
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
    let path = dir.join(format!("{safe}.jpg"));
    std::fs::write(&path, jpeg).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(at: f64) -> NowPlaying {
        NowPlaying { title: Some("a".into()), position: at, speed: 1.0, playing: true, duration: 100.0, ..Default::default() }
    }

    #[test]
    fn the_position_moving_along_needs_no_update() {
        assert!(!needs_update(&playing(10.0), &playing(10.5), 3));
    }

    #[test]
    fn a_seek_needs_an_update() {
        assert!(needs_update(&playing(10.0), &playing(40.0), 3));
    }

    #[test]
    fn pausing_or_a_new_song_needs_an_update() {
        assert!(needs_update(&playing(10.0), &NowPlaying { playing: false, ..playing(10.0) }, 3));
        assert!(needs_update(&playing(10.0), &NowPlaying { title: Some("b".into()), ..playing(10.5) }, 3));
        assert!(needs_update(&playing(10.0), &NowPlaying::default(), 3));
    }

    #[test]
    fn playing_refreshes_every_five_seconds() {
        assert!(needs_update(&playing(10.0), &playing(10.5), 10));
    }
}

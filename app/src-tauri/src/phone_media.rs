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

use sono_core::dsp::BandMapper;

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
    if p.cmd == "resume" {
        // a home screen widget's play button started Sono: not on Android's thread, it waits
        let app = app.clone();
        std::thread::spawn(move || resume(&app));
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

/// Carry on with the last song, once it's been put back after a start.
fn resume(app: &AppHandle) {
    let st = app.state::<AppState>();
    let loaded = || st.engine_if_open().is_some_and(|e| e.has_track());
    for _ in 0..40 {
        if loaded() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let Ok(engine) = st.engine() else { return };
    if state::play_or_start(app, &engine) {
        engine.play();
    }
    let _ = app.emit("sono://status", state::status(&st));
}

/// Android's yes or no.
#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct Answer {
    on: bool,
}

/// When Sono was installed and when it was last updated (the same moment if it never was).
#[cfg(target_os = "android")]
pub fn install_times(app: &AppHandle) -> Option<(i64, i64)> {
    #[derive(Deserialize)]
    struct Times {
        first: i64,
        last: i64,
    }
    let phone = app.try_state::<Phone<tauri::Wry>>()?;
    phone.0.run_mobile_plugin::<Times>("installTimes", ()).ok().map(|t| (t.first, t.last))
}

/// Ask the phone's home screen to add a Sono widget. False: it can't be asked, so it has to be
/// added by hand.
#[tauri::command]
#[allow(unused_variables)]
pub fn phone_add_widget(app: AppHandle, which: String) -> bool {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        #[derive(Serialize)]
        struct Which {
            which: String,
        }
        return phone.0.run_mobile_plugin::<Answer>("addWidget", Which { which }).is_ok_and(|a| a.on);
    }
    false
}

/// Whether the player in Android's notification shade and on the lock screen shows Sono's wave;
/// `on` changes it.
#[tauri::command]
#[allow(unused_variables)]
pub fn phone_wave(app: AppHandle, on: Option<bool>) -> bool {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        #[derive(Serialize)]
        struct Ask {
            on: Option<bool>,
        }
        if let Ok(a) = phone.0.run_mobile_plugin::<Answer>("waveSetting", Ask { on }) {
            return a.on;
        }
    }
    on.unwrap_or(true)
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
    let mut ear = Ear::default();
    let mut foot = Foot::default();
    // somebody could be looking at the widgets or Android's player: only then it's worth
    // listening closely enough to tap along
    let mut watched = false;
    loop {
        if watched && shown.playing {
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(50));
                let st = app.state::<AppState>();
                let Some(engine) = st.engine_if_open() else { continue };
                if foot.taps(&engine.window(4096), engine.sample_rate) {
                    send_beat(app);
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(500));
        }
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
        // the wave on Android's player and on the widgets
        if shown.playing
            && let Some(engine) = st.engine_if_open()
        {
            let wave = ear.hear(&engine.window(4096), engine.sample_rate);
            watched = send_wave(app, wave);
        }
    }
}

/// How loud the music is, 0 to 1.
#[derive(Serialize, Clone, Copy, PartialEq, Debug, Default)]
struct Wave {
    low: f32,
    mid: f32,
    high: f32,
}

#[derive(Default)]
struct Ear {
    mapper: Option<BandMapper>,
    last: Wave,
}

impl Ear {
    /// Listens to the newest bit of music. Goes up at once and comes down slowly, like the
    /// wave inside Sono.
    fn hear(&mut self, samples: &[f32], rate: u32) -> Wave {
        if self.mapper.as_ref().is_none_or(|m| m.sample_rate != rate) {
            self.mapper = Some(BandMapper::new(4096, rate, 35.0, 14000.0, 12));
        }
        let Some(mapper) = self.mapper.as_mut() else { return self.last };
        let bands = mapper.magnitudes(samples, -70.0);
        // between the loudest band and the average one; music is always quieter up high, so each
        // part starts counting from its own floor
        let level = |b: &[f32], floor: f32| {
            let loudest = b.iter().cloned().fold(0.0, f32::max);
            let average = b.iter().sum::<f32>() / b.len() as f32;
            (((loudest + average) / 2.0 - floor) / 0.5).clamp(0.0, 1.0)
        };
        let fall = |new: f32, old: f32| if new > old { new } else { old + (new - old) * 0.4 };
        self.last = Wave {
            low: fall(level(&bands[..4], 0.42), self.last.low),
            mid: fall(level(&bands[4..8], 0.35), self.last.mid),
            high: fall(level(&bands[8..], 0.25), self.last.high),
        };
        self.last
    }
}

/// Taps along: hears the hits in the music, a drum or a strummed chord.
#[derive(Default)]
struct Foot {
    /// How strong the bass and everything together usually are, and were just now.
    usual: [f32; 2],
    before: [f32; 2],
    /// Listens since the last hit.
    since: u32,
}

impl Foot {
    /// Call it every 50 ms with the newest bit of music. True: that was a hit.
    fn taps(&mut self, samples: &[f32], rate: u32) -> bool {
        // everything below about 150 Hz (the first part only gets the filter going)
        let k = 1.0 - (-std::f32::consts::TAU * 150.0 / rate as f32).exp();
        let (mut a, mut b) = (0.0f32, 0.0f32);
        let newest = samples.len().saturating_sub((rate / 20) as usize);
        let mut sums = [0.0f32; 2];
        for (i, s) in samples.iter().enumerate() {
            a += (s - a) * k;
            b += (a - b) * k;
            if i >= newest {
                sums[0] += b * b;
                sums[1] += s * s;
            }
        }
        let n = (samples.len() - newest).max(1) as f32;
        let now = sums.map(|s| (s / n).sqrt());
        let mut hit = false;
        for (i, &e) in now.iter().enumerate() {
            hit |= e > 0.01 && e > self.usual[i] * 1.3 && e > self.before[i] * 1.12;
            self.usual[i] += (e - self.usual[i]) * 0.05;
        }
        self.before = now;
        self.since += 1;
        // (one drum isn't two beats)
        let hit = hit && self.since >= 5;
        if hit {
            self.since = 0;
        }
        hit
    }
}

/// True: somebody could be looking at it.
#[allow(unused_variables)]
fn send_wave(app: &AppHandle, wave: Wave) -> bool {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        return phone.0.run_mobile_plugin::<Answer>("wave", wave).is_ok_and(|a| a.on);
    }
    false
}

#[allow(unused_variables)]
fn send_beat(app: &AppHandle) {
    #[cfg(target_os = "android")]
    if let Some(phone) = app.try_state::<Phone<tauri::Wry>>() {
        let _ = phone.0.run_mobile_plugin::<serde_json::Value>("beat", ());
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
    let jpeg = if album_id.starts_with("web:") { fetched().or_else(|| sono_core::library::cover_thumb(track, 800))? } else { sono_core::library::cover_thumb(track, 800)? };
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

    /// How often it taps in ten seconds of `song`.
    fn taps(song: impl Fn(f32) -> f32) -> usize {
        let samples: Vec<f32> = (0..44100 * 10).map(|i| song(i as f32 / 44100.0)).collect();
        let mut foot = Foot::default();
        (4096..samples.len()).step_by(2205).filter(|&end| foot.taps(&samples[end - 4096..end], 44100)).count()
    }

    #[test]
    fn it_taps_along_with_the_drum() {
        use std::f32::consts::TAU;
        let kick = |t: f32, every: f32| 0.6 * (-(t % every) * 14.0).exp() * (TAU * 60.0 * t).sin();
        let band = |t: f32| 0.12 * (TAU * 220.0 * t).sin() + 0.08 * (TAU * 331.0 * t).sin();
        // 120 and 75 beats a minute, with something playing over it
        let fast = taps(|t| kick(t, 0.5) + band(t));
        assert!((18..=21).contains(&fast), "{fast}");
        let slow = taps(|t| kick(t, 0.8) + band(t));
        assert!((11..=14).contains(&slow), "{slow}");
        // one long note, and nothing at all
        assert!(taps(band) <= 1);
        assert_eq!(taps(|_| 0.0), 0);
    }

    #[test]
    fn the_wave_hears_bass_as_bass_and_calms_down_in_silence() {
        let tone = |hz: f32| (0..4096).map(|i| 0.7 * (std::f32::consts::TAU * hz * i as f32 / 44100.0).sin()).collect::<Vec<f32>>();
        let mut ear = Ear::default();
        let bass = ear.hear(&tone(70.0), 44100);
        assert!(bass.low > bass.mid && bass.low > bass.high, "{bass:?}");
        let after = (0..8).map(|_| ear.hear(&[0.0; 4096], 44100)).last().unwrap();
        assert!(after.low < 0.02 && after.low < bass.low, "{after:?}");
        let mut ear = Ear::default();
        let hiss = ear.hear(&tone(9000.0), 44100);
        assert!(hiss.high > hiss.low, "{hiss:?}");
    }

    #[test]
    fn playing_refreshes_every_five_seconds() {
        assert!(needs_update(&playing(10.0), &playing(10.5), 10));
    }
}

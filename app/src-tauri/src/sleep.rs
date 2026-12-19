//! The sleep timer: stop the music after a while, or when this song ends.
//!
//! It lives here rather than in the interface because a phone with its screen off may hold
//! the page's timers back, while the player's own ticker keeps running. For the last few
//! seconds the volume slides down, so it fades out instead of cutting off.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sono_core::engine::Engine;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{self, AppState};

/// How long the fade at the end takes.
const FADE: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Timer {
    /// Stop at this moment.
    At(Instant),
    /// Stop once the playing song runs out.
    EndOfSong,
}

struct Sleep {
    timer: Timer,
    /// The volume from before the fade began, put back after the music stops.
    volume: Option<f32>,
}

static SLEEP: Mutex<Option<Sleep>> = Mutex::new(None);

/// What the interface shows.
#[derive(Clone, Serialize, Debug, PartialEq, Default)]
pub struct SleepView {
    /// When it stops, in milliseconds since 1970 (the page counts down from it).
    pub ends_at: Option<u64>,
    pub end_of_song: bool,
}

fn view(s: &Option<Sleep>) -> SleepView {
    match s.as_ref().map(|s| s.timer) {
        Some(Timer::At(at)) => {
            let left = at.saturating_duration_since(Instant::now());
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default();
            SleepView {
                ends_at: Some((now + left).as_millis() as u64),
                end_of_song: false,
            }
        }
        Some(Timer::EndOfSong) => SleepView {
            ends_at: None,
            end_of_song: true,
        },
        None => SleepView::default(),
    }
}

fn lock() -> std::sync::MutexGuard<'static, Option<Sleep>> {
    SLEEP.lock().unwrap_or_else(|e| e.into_inner())
}

/// Put the volume back if a fade had lowered it, and forget the timer.
fn clear(engine: Option<&Engine>) {
    if let Some(s) = lock().take()
        && let (Some(v), Some(e)) = (s.volume, engine)
    {
        e.set_volume(v);
    }
}

/// How loud to play with `left` to go: 1 until the fade starts, then down to 0.
pub fn fade_level(left: Duration) -> f32 {
    if left >= FADE {
        1.0
    } else {
        // a curve, since ears hear loudness that way: a straight line sounds like it drops late
        let x = left.as_secs_f32() / FADE.as_secs_f32();
        x * x
    }
}

/// Set the timer: `minutes` from now, or the end of this song, or neither (off).
#[tauri::command]
pub fn sleep_set(app: AppHandle, minutes: Option<u32>, end_of_song: bool) -> SleepView {
    let st = app.state::<AppState>();
    clear(st.engine_if_open().as_deref());
    let timer = match (minutes, end_of_song) {
        (_, true) => Some(Timer::EndOfSong),
        (Some(m), false) if m > 0 => Some(Timer::At(
            Instant::now() + Duration::from_secs(u64::from(m) * 60),
        )),
        _ => None,
    };
    let mut s = lock();
    *s = timer.map(|timer| Sleep {
        timer,
        volume: None,
    });
    let v = view(&s);
    drop(s);
    let _ = app.emit("sono://sleep", v.clone());
    v
}

#[tauri::command]
pub fn sleep_get() -> SleepView {
    view(&lock())
}

/// The volume was changed by hand during the fade: that's the one to go back to.
pub fn volume_set(volume: f32) {
    if let Some(s) = lock().as_mut()
        && s.volume.is_some()
    {
        s.volume = Some(volume);
    }
}

/// Called by the player's ticker several times a second. Fades, and pauses when it's time.
pub fn tick(app: &AppHandle, engine: &Engine) {
    let mut s = lock();
    let Some(sleep) = s.as_mut() else { return };
    let Timer::At(at) = sleep.timer else { return };
    let left = at.saturating_duration_since(Instant::now());
    if !left.is_zero() {
        if left < FADE && engine.is_playing() {
            let base = *sleep.volume.get_or_insert(engine.volume());
            engine.set_volume(base * fade_level(left));
        }
        return;
    }
    drop(s);
    stop(app, engine);
}

/// The song ran out. True when the timer was waiting for that and the music has stopped,
/// so the ticker shouldn't move on to the next song.
pub fn song_ended(app: &AppHandle, engine: &Engine) -> bool {
    if !matches!(lock().as_ref().map(|s| s.timer), Some(Timer::EndOfSong)) {
        return false;
    }
    engine.seek_to(0.0);
    stop(app, engine);
    true
}

fn stop(app: &AppHandle, engine: &Engine) {
    engine.pause();
    clear(Some(engine));
    let st = app.state::<AppState>();
    let _ = app.emit("sono://sleep", SleepView::default());
    let _ = app.emit("sono://status", state::status(&st));
    let _ = app.emit("sono://toast", "Sleep timer: paused the music. Good night!");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_only_at_the_end() {
        assert_eq!(fade_level(Duration::from_secs(600)), 1.0);
        assert_eq!(fade_level(FADE), 1.0);
        assert_eq!(fade_level(Duration::ZERO), 0.0);
        let half = fade_level(FADE / 2);
        assert!(half > 0.2 && half < 0.3, "{half}");
        // always getting quieter
        let mut last = 1.0;
        for ms in (0..=FADE.as_millis() as u64).rev().step_by(500) {
            let v = fade_level(Duration::from_millis(ms));
            assert!(v <= last);
            last = v;
        }
    }

    #[test]
    fn view_counts_down() {
        assert_eq!(view(&None), SleepView::default());
        let eos = Some(Sleep {
            timer: Timer::EndOfSong,
            volume: None,
        });
        assert_eq!(
            view(&eos),
            SleepView {
                ends_at: None,
                end_of_song: true
            }
        );
        let soon = Some(Sleep {
            timer: Timer::At(Instant::now() + Duration::from_secs(60)),
            volume: None,
        });
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let ends = view(&soon).ends_at.unwrap();
        assert!(ends >= now + 59_000 && ends <= now + 61_000);
    }
}

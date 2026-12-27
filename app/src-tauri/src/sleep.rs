//! The sleep timer: stop the music after a while, or when this song ends.
//!
//! It lives here rather than in the interface because a phone with its screen off may hold
//! the page's timers back, while the player's own ticker keeps running. For the last half
//! minute the music gets quieter and quieter, so it fades away instead of cutting off.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sono_core::engine::Engine;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{self, AppState};

/// How long the fade at the end takes, at most (see `fade_for`).
const FADE: Duration = Duration::from_secs(30);
/// The longest timer: a day.
const LONGEST: u32 = 24 * 60;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Timer {
    /// Stop at this moment.
    At(Instant),
    /// Stop once the playing song runs out.
    EndOfSong,
}

struct Sleep {
    timer: Timer,
    /// How long before the end the music starts to fade.
    fade: Duration,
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
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            SleepView { ends_at: Some((now + left).as_millis() as u64), end_of_song: false }
        }
        Some(Timer::EndOfSong) => SleepView { ends_at: None, end_of_song: true },
        None => SleepView::default(),
    }
}

fn lock() -> std::sync::MutexGuard<'static, Option<Sleep>> {
    SLEEP.lock().unwrap_or_else(|e| e.into_inner())
}

/// Forget the timer, and come back up if it was fading.
fn clear(engine: Option<&Engine>) {
    if lock().take().is_some()
        && let Some(e) = engine
    {
        e.lull(1.0, 0.5);
    }
}

/// How long to fade for at the end of something this long: a short one isn't all fade.
fn fade_for(whole: Duration) -> Duration {
    FADE.min(whole / 4)
}

/// How far up to be with `left` to go: 1 until the fade starts, then evenly down to 0.
fn fade_level(left: Duration, fade: Duration) -> f32 {
    if left >= fade { 1.0 } else { left.as_secs_f32() / fade.as_secs_f32() }
}

/// Follow the fade. Asked for several times a second, so it's always on its way to where it
/// should be a moment from now.
fn follow(engine: &Engine, left: Duration, fade: Duration) {
    const STEP: Duration = Duration::from_millis(150);
    engine.lull(fade_level(left.saturating_sub(STEP), fade), STEP.as_secs_f64());
}

/// Set the timer: `minutes` from now, or the end of this song, or neither (off).
#[tauri::command]
pub fn sleep_set(app: AppHandle, minutes: Option<u32>, end_of_song: bool) -> SleepView {
    let st = app.state::<AppState>();
    clear(st.engine_if_open().as_deref());
    let timer = match (minutes, end_of_song) {
        (_, true) => Some(Sleep { timer: Timer::EndOfSong, fade: FADE }),
        (Some(m), false) if m > 0 => {
            let whole = Duration::from_secs(u64::from(m.min(LONGEST)) * 60);
            Some(Sleep { timer: Timer::At(Instant::now() + whole), fade: fade_for(whole) })
        }
        _ => None,
    };
    let mut s = lock();
    *s = timer;
    let v = view(&s);
    drop(s);
    let _ = app.emit("sono://sleep", v.clone());
    v
}

#[tauri::command]
pub fn sleep_get() -> SleepView {
    view(&lock())
}

/// Whether the music stops when this song does (so no other should come in under it).
pub fn ends_with_song() -> bool {
    matches!(lock().as_ref().map(|s| s.timer), Some(Timer::EndOfSong))
}

/// Called by the player's ticker several times a second. Fades, and pauses when it's time.
pub fn tick(app: &AppHandle, engine: &Engine) {
    let s = lock();
    let Some(sleep) = s.as_ref() else { return };
    let at = match sleep.timer {
        Timer::At(at) => at,
        Timer::EndOfSong => {
            // (while a song still downloads, where it ends is only a guess)
            if engine.has_whole_track() {
                let secs = |s: f64| Duration::try_from_secs_f64(s.max(0.0)).unwrap_or(Duration::MAX);
                let whole = secs(engine.duration() / engine.speed());
                follow(engine, secs((engine.duration() - engine.position()) / engine.speed()), fade_for(whole));
            }
            return;
        }
    };
    let left = at.saturating_duration_since(Instant::now());
    if !left.is_zero() {
        follow(engine, left, sleep.fade);
        return;
    }
    drop(s);
    stop(app, engine);
}

/// The song ran out. True when the timer was waiting for that and the music has stopped,
/// so the ticker shouldn't move on to the next song.
pub fn song_ended(app: &AppHandle, engine: &Engine) -> bool {
    if !ends_with_song() {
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
        assert_eq!(fade_level(Duration::from_secs(600), FADE), 1.0);
        assert_eq!(fade_level(FADE, FADE), 1.0);
        assert_eq!(fade_level(FADE / 2, FADE), 0.5);
        assert_eq!(fade_level(Duration::ZERO, FADE), 0.0);
        assert_eq!(fade_level(Duration::ZERO, Duration::ZERO), 1.0, "nothing to fade in");
        // always getting quieter
        let mut last = 1.0;
        for ms in (0..=FADE.as_millis() as u64).rev().step_by(500) {
            let v = fade_level(Duration::from_millis(ms), FADE);
            assert!(v <= last);
            last = v;
        }
    }

    #[test]
    fn a_short_timer_isnt_all_fade() {
        assert_eq!(fade_for(Duration::from_secs(60)), Duration::from_secs(15));
        assert_eq!(fade_for(Duration::from_secs(3600)), FADE);
    }

    #[test]
    fn view_counts_down() {
        assert_eq!(view(&None), SleepView::default());
        let eos = Some(Sleep { timer: Timer::EndOfSong, fade: FADE });
        assert_eq!(view(&eos), SleepView { ends_at: None, end_of_song: true });
        let soon = Some(Sleep { timer: Timer::At(Instant::now() + Duration::from_secs(60)), fade: FADE });
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let ends = view(&soon).ends_at.unwrap();
        assert!(ends >= now + 59_000 && ends <= now + 61_000);
    }
}

//! Online or offline, as the player and the interface see it.
//!
//! Sono starts out assuming it's online and only checks when something that needs the web
//! fails (or the interface asks). Once it knows it's offline it says so once
//! (`sono://online` = false), skips online songs that aren't saved instead of trying each
//! one, and keeps a quiet eye on the connection in the background until it's back
//! (`sono://online` = true), so screens like Discover can pick up where they left off.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{blocking, Fail};

static ONLINE: AtomicBool = AtomicBool::new(true);
static WATCHING: AtomicBool = AtomicBool::new(false);
/// The last answer and when it came. Held while checking, so a burst of failures (a page of
/// cover art, say) waits for one check instead of starting one each.
static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// How long an answer is trusted before checking again.
const FRESH: Duration = Duration::from_secs(5);
/// How long one check may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(4);
/// How often to look again while offline.
const WATCH_EVERY: Duration = Duration::from_secs(8);

/// What Sono believes right now, without checking.
pub fn is_online() -> bool {
    ONLINE.load(Ordering::SeqCst) && !offline_mode()
}

// ---- offline mode (Settings): Sono never goes online, internet or not ----

/// The note that offline mode is on. It's a file (not just the interface's own storage) so
/// it already counts while Sono is starting, before the window is there.
fn note(data: &Path) -> PathBuf {
    data.join("offline-mode")
}

pub fn offline_mode() -> bool {
    sono_core::net::blocked()
}

/// At start, before anything could go online.
pub fn restore_offline_mode(data: &Path) {
    sono_core::net::set_blocked(note(data).exists());
}

#[tauri::command]
pub fn offline_mode_get() -> bool {
    offline_mode()
}

/// Turn offline mode on or off, and remember it.
#[tauri::command]
pub async fn offline_mode_set(app: AppHandle, on: bool) -> Result<bool, Fail> {
    let newly = on && !offline_mode();
    if on {
        // Strictly cut off the internet right away, before even waiting for the blocking pool or disk.
        sono_core::net::set_blocked(true);
        ONLINE.store(false, Ordering::SeqCst);
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(web) = app.try_state::<crate::web::WebState>() {
            web.abort_online_work();
        }
        let _ = app.emit("sono://online", false);
    }
    if newly && let Some(title) = crate::state::leave_online(&app) {
        let _ = app.emit("sono://toast", format!("You're offline, and “{title}” isn't in your downloads, so it stopped."));
    }
    blocking(move || {
        let data = app.path().app_data_dir().map_err(|e| crate::commands::fail(e.to_string()))?;
        let file = note(&data);
        let saved = if on {
            std::fs::create_dir_all(&data).and_then(|_| std::fs::write(&file, b"on"))
        } else {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        };
        // going offline counts even if it couldn't be remembered; going online waits until
        // it is, or the next start would surprise you
        if on || saved.is_ok() {
            sono_core::net::set_blocked(on);
        }
        saved.map_err(|e| crate::commands::fail(format!("couldn't remember that for next time ({e})")))?;
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if !on {
            // tell every screen straight away; if there's no internet, the first thing that
            // needs it finds out
            ONLINE.store(true, Ordering::SeqCst);
            check(&app);
        }
        let _ = app.emit("sono://online", is_online());
        Ok(offline_mode())
    })
    .await
}

/// Check the connection now (or use an answer from the last few seconds).
pub fn check(app: &AppHandle) -> bool {
    if offline_mode() {
        return false;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, ok)) = *last
        && at.elapsed() < FRESH
    {
        return ok;
    }
    let ok = sono_core::reach::online(CHECK_TIMEOUT);
    *last = Some((Instant::now(), ok));
    drop(last);
    set(app, ok);
    ok
}

/// Something that needed the web just worked: the connection is fine.
pub fn worked(app: &AppHandle) {
    if !is_online() && !offline_mode() {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), true));
        set(app, true);
    }
}

fn set(app: &AppHandle, ok: bool) {
    if ONLINE.swap(ok, Ordering::SeqCst) != ok {
        let _ = app.emit("sono://online", ok);
        if ok {
            let app = app.clone();
            std::thread::spawn(move || crate::lyrics::catch_up(&app));
        }
    }
    if !ok {
        watch(app);
    }
}

/// While offline, look again every few seconds until the connection is back.
fn watch(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("sono-online-watch".into()).spawn(move || {
        loop {
            std::thread::sleep(WATCH_EVERY);
            if is_online() || offline_mode() {
                break; // something else already saw it come back, or nobody's asking any more
            }
            if sono_core::reach::online(CHECK_TIMEOUT) {
                *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), true));
                set(&app, true);
                break;
            }
        }
        WATCHING.store(false, Ordering::SeqCst);
        // it may have dropped again in the moment between the last look and now
        if !is_online() && !offline_mode() {
            watch(&app);
        }
    });
    if spawned.is_err() {
        WATCHING.store(false, Ordering::SeqCst);
    }
}

pub const OFFLINE: &str = "You're offline. Your own songs and anything you've saved still play; online songs come back when the internet does.";

/// The error to show for something that needed the web and failed: "you're offline" (with
/// its own code, so the interface can show its offline look) when that's why, otherwise
/// the original message.
pub fn explain(app: &AppHandle, message: impl Into<String>) -> Fail {
    if check(app) {
        crate::commands::fail(message)
    } else {
        offline()
    }
}

pub const OFFLINE_MODE: &str = "Offline mode is on, so Sono stays off the internet. You can turn it off in Settings.";

pub const NEVER_ONLINE: &str = "This Sono never goes online, so it can't do that.";

pub fn offline() -> Fail {
    if sono_core::net::ALWAYS_OFFLINE {
        return Fail::new("offline-mode", NEVER_ONLINE);
    }
    if offline_mode() { Fail::new("offline-mode", OFFLINE_MODE) } else { Fail::new("offline", OFFLINE) }
}

/// Whether the internet is there, checked now. For the interface: it asks when the
/// computer says its network changed, and before showing online screens.
#[tauri::command]
pub async fn net_check(app: AppHandle) -> Result<bool, Fail> {
    blocking(move || Ok(check(&app))).await
}

/// What Sono believes right now, without checking.
#[tauri::command]
pub fn net_online() -> bool {
    is_online()
}

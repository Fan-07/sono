//! Online or offline, as the player and the interface see it.
//!
//! Sono starts out assuming it's online and only checks when something that needs the web
//! fails (or the interface asks). Once it knows it's offline it says so once
//! (`sono://online` = false), skips online songs that aren't saved instead of trying each
//! one, and keeps a quiet eye on the connection in the background until it's back
//! (`sono://online` = true), so screens like Discover can pick up where they left off.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::commands::{Fail, blocking};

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
    ONLINE.load(Ordering::SeqCst)
}

/// Check the connection now (or use an answer from the last few seconds).
pub fn check(app: &AppHandle) -> bool {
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
    if !is_online() {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), true));
        set(app, true);
    }
}

fn set(app: &AppHandle, ok: bool) {
    if ONLINE.swap(ok, Ordering::SeqCst) != ok {
        let _ = app.emit("sono://online", ok);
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
    let spawned = std::thread::Builder::new()
        .name("sono-online-watch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(WATCH_EVERY);
                if is_online() {
                    break; // something else already saw it come back
                }
                if sono_core::reach::online(CHECK_TIMEOUT) {
                    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), true));
                    set(&app, true);
                    break;
                }
            }
            WATCHING.store(false, Ordering::SeqCst);
            // it may have dropped again in the moment between the last look and now
            if !is_online() {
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

pub fn offline() -> Fail {
    Fail::new("offline", OFFLINE)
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

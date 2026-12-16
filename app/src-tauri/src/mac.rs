//! Mac-only touches, so Sono looks at home there.

use objc2_app_kit::{NSWindow, NSWindowTitleVisibility};
use tauri::{TitleBarStyle, WebviewWindow};

/// Lets the Sono window run all the way up under the red/yellow/green buttons, like Music and
/// Finder do, instead of sitting below a grey title bar. That way "App transparency" covers
/// the whole window too, not everything but a solid strip along the top.
/// The interface leaves room for the buttons (see `.mac` in App.svelte).
pub fn window_style(w: &WebviewWindow) {
    let _ = w.set_title_bar_style(TitleBarStyle::Overlay);
    if let Ok(ptr) = w.ns_window() {
        // SAFETY: `ns_window` is this window's NSWindow, alive as long as `w` is, and setup
        // runs on the main thread, where AppKit wants it touched.
        let ns: &NSWindow = unsafe { &*ptr.cast() };
        // the name stays in the Window menu and Mission Control, just not drawn over the app
        ns.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    }
}

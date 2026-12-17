//! Mac-only touches, so Sono looks at home there.

use objc2_app_kit::{NSWindow, NSWindowTitleVisibility};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, TitleBarStyle, WebviewWindow, Wry};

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

/// The menu bar: the usual Mac menus (Sono, File, Edit, View, Window, Help), plus Controls,
/// like Music has, with the shortcuts Mac music apps use. Picking one tells the interface
/// (`sono://menu`), which does exactly what its own buttons do.
pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    // no shortcut on Play/Pause: a bare Space here would also fire while typing in a search box.
    // Space still plays and pauses inside the window.
    let item = |id: &str, label: &str, keys: Option<&str>| MenuItem::with_id(app, format!("sono:{id}"), label, true, keys);
    let controls = Submenu::with_items(
        app,
        "Controls",
        true,
        &[
            &item("toggle", "Play / Pause", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item("next", "Next Song", Some("Cmd+Right"))?,
            &item("prev", "Previous Song", Some("Cmd+Left"))?,
            &PredefinedMenuItem::separator(app)?,
            &item("louder", "Volume Up", Some("Cmd+Up"))?,
            &item("quieter", "Volume Down", Some("Cmd+Down"))?,
            &item("mute", "Mute", Some("Cmd+Alt+Down"))?,
        ],
    )?;
    // the sleep timer, like the moon button by the speed pill
    let sleep = Submenu::with_items(
        app,
        "Sleep Timer",
        true,
        &[
            &MenuItem::with_id(app, "sleep:15", "In 15 Minutes", true, None::<&str>)?,
            &MenuItem::with_id(app, "sleep:30", "In 30 Minutes", true, None::<&str>)?,
            &MenuItem::with_id(app, "sleep:60", "In 1 Hour", true, None::<&str>)?,
            &MenuItem::with_id(app, "sleep:song", "At the End of This Song", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "sleep:off", "Turn Off", true, None::<&str>)?,
        ],
    )?;
    controls.append_items(&[&PredefinedMenuItem::separator(app)?, &sleep])?;
    // after Sono, File, Edit, View; before Window and Help
    menu.insert(&controls, 4)?;
    Ok(menu)
}

/// A menu item was picked: Controls items go to the interface, the rest Tauri handles.
pub fn on_menu(app: &AppHandle, id: &str) {
    if let Some(action) = id.strip_prefix("sono:") {
        let _ = app.emit("sono://menu", action);
    } else if let Some(when) = id.strip_prefix("sleep:") {
        // (sleep_set tells the interface itself)
        let _ = match when {
            "song" => crate::sleep::sleep_set(app.clone(), None, true),
            "off" => crate::sleep::sleep_set(app.clone(), None, false),
            m => crate::sleep::sleep_set(app.clone(), m.parse().ok(), false),
        };
    }
}

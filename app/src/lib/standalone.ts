// "Sono Offline": the same app, built as one of its own (TAURI_SONO_OFFLINE=1 while building,
// see docs/offline-app.md). It opens on your library with nothing to switch on, and has no
// online parts and no Cipher at all. The Rust side and the Android project read the same
// setting, so the three always agree.
declare const __SONO_OFFLINE__: boolean;

export const standalone: boolean = typeof __SONO_OFFLINE__ !== "undefined" && __SONO_OFFLINE__;

/** What the app calls itself. */
export const appName = standalone ? "Sono Offline" : "Sono";

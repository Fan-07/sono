// Which kind of device Sono is running on. Phones get a bottom bar, "Add songs" instead of
// folders (phones don't let apps browse folders), and no terminal extras.

/** Android or iPhone/iPad (Tauri's phone apps run in the system's web view). */
export const phone = typeof navigator !== "undefined" && /Android|iPhone|iPad|iPod/i.test(navigator.userAgent);

/** A Mac (the app runs in Safari's web view there, which still calls itself "Macintosh"). */
export const mac = !phone && typeof navigator !== "undefined" && /Macintosh|Mac OS X/i.test(navigator.userAgent);

export const linux = !phone && typeof navigator !== "undefined" && /Linux/i.test(navigator.userAgent);

/** Shortcuts as this computer's keyboard spells them (⌘ on a Mac). */
export const keys = {
  search: mac ? "⌘K" : "Ctrl+K",
  safeMode: mac ? "⌘⇧0" : "Ctrl+Shift+0",
};

/** A tiny tap of the phone's vibration, for a long-press or a swipe that did something.
 *  Does nothing on computers. */
export function buzz(ms = 12) {
  if (phone && typeof navigator.vibrate === "function") navigator.vibrate(ms);
}

/** The audio types the file pickers offer. */
export const AUDIO_EXTENSIONS = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"];

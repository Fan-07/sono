// Which kind of device Sono is running on. Phones get a bottom bar, "Add songs" instead of
// folders (phones don't let apps browse folders), and no terminal extras.

/** Android or iPhone/iPad (Tauri's phone apps run in the system's web view). */
export const phone = typeof navigator !== "undefined" && /Android|iPhone|iPad|iPod/i.test(navigator.userAgent);

/** A Mac (the app runs in Safari's web view there, which still calls itself "Macintosh"). */
export const mac = !phone && typeof navigator !== "undefined" && /Macintosh|Mac OS X/i.test(navigator.userAgent);

/** The audio types the file pickers offer. */
export const AUDIO_EXTENSIONS = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"];

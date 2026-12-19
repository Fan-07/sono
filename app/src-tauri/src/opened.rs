//! Songs opened with Sono on a computer: double-clicked or "Open With → Sono" in Finder,
//! dropped on its Dock icon, or (Linux) picked in a file manager, which starts Sono with the
//! files after its name. (Phones have their own way in, see phone_media.rs.)
//!
//! The interface may not be up yet when they arrive (Sono was started *by* opening them), so
//! they wait here until it asks; `sono://opened` tells an interface that's already running.
#![cfg_attr(mobile, allow(dead_code))] // (phones only ask; nothing on a phone adds)

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter};

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Files to play, from wherever they came.
pub fn add(app: &AppHandle, files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    OPENED.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
    let _ = app.emit("sono://opened", ());
}

/// The files Sono was started with (`sono-desktop song.mp3 …`), skipping anything that
/// isn't a file or folder that exists (like the flags some launchers add).
pub fn from_args(args: impl Iterator<Item = String>) -> Vec<PathBuf> {
    args.map(PathBuf::from).filter(|p| p.exists()).collect()
}

/// The songs opened with Sono since the interface last asked, once.
#[tauri::command]
pub fn desktop_take_opened() -> Vec<PathBuf> {
    std::mem::take(&mut *OPENED.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_files_count_as_opened() {
        let f = std::env::temp_dir().join(format!("sono-opened-{}.wav", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        let args = vec![f.to_string_lossy().into_owned(), "--some-flag".into(), "/no/such/song.mp3".into()];
        assert_eq!(from_args(args.into_iter()), vec![f.clone()]);
        std::fs::remove_file(f).ok();
    }
}

//! Whether Sono was just installed, for the welcome screen: a new install gets one, an update
//! never does. Deleted and installed again counts as new, even when Android puts the old data
//! back from its backup.

use std::path::Path;
use std::sync::OnceLock;

use serde::Serialize;
use tauri::AppHandle;

static HAD_DATA: OnceLock<bool> = OnceLock::new();

#[derive(Serialize, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FirstRun {
    /// Sono had saved something here before it was opened this time.
    had_data: bool,
    /// Phones: when this copy was installed. It stays the same through updates.
    installed: Option<i64>,
    /// Phones: this copy has been updated since.
    updated: bool,
}

/// Look before this run saves anything itself.
pub fn look(data: &Path) {
    let _ = HAD_DATA.set(has_data(data));
}

fn has_data(data: &Path) -> bool {
    ["library.json", "session.json", "playlists.json", "history.json"].iter().any(|f| data.join(f).exists())
}

#[tauri::command]
#[allow(unused_variables)]
pub fn first_run(app: AppHandle) -> FirstRun {
    let had_data = HAD_DATA.get().copied().unwrap_or(true);
    #[cfg(target_os = "android")]
    if let Some((first, last)) = crate::phone_media::install_times(&app) {
        return FirstRun { had_data, installed: Some(first), updated: last > first };
    }
    FirstRun { had_data, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_saved_before_counts() {
        let dir = std::env::temp_dir().join(format!("sono-first-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!has_data(&dir));
        std::fs::write(dir.join("session.json"), "{}").unwrap();
        assert!(has_data(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

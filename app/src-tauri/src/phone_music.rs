//! Sono Offline on a phone: the music that's already there, played from where it is and edited
//! where it is, instead of copies inside Sono (docs/offline-app.md).
//!
//! Android's side is gen/android/.../PhoneMusic.kt: it lists the songs, asks the person for
//! permission to see them, and asks again before a batch of them is changed (that's Android's
//! rule for files other apps put there; one question covers the whole batch).
//! Everywhere else these do nothing, and edits go straight into the files as always.

use std::path::Path;
#[cfg(target_os = "android")]
use std::{collections::HashMap, path::PathBuf};

use sono_core::library::{self, Change};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};
#[cfg(target_os = "android")]
use tauri::Manager;

use crate::commands::{Fail, LibraryView};

#[cfg(target_os = "android")]
struct Music<R: Runtime>(tauri::plugin::PluginHandle<R>);

/// The plugin that connects to PhoneMusic.kt.
#[cfg_attr(desktop, allow(dead_code))]
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("sono-music")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin("io.github.fan07.sono", "MusicPlugin")?;
                app.manage(Music(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// The phone's own songs, into the library. `ask`: the person pressed the button, so Android may
/// ask for permission. Without it (each time Sono opens) this only catches up with songs that
/// came or went, and answers null when there's nothing new.
#[tauri::command]
pub async fn phone_music(app: AppHandle, ask: bool) -> Result<Option<LibraryView>, Fail> {
    #[cfg(target_os = "android")]
    if sono_core::net::ALWAYS_OFFLINE {
        return crate::commands::blocking(move || android::catch_up(&app, ask)).await;
    }
    let _ = (app, ask);
    Ok(None)
}

/// Changes song files: the phone's own through Android, everything else directly.
pub struct Writer {
    /// The phone's songs in this batch, and Android's link to each (None: not on its list).
    #[cfg(target_os = "android")]
    links: HashMap<PathBuf, Option<String>>,
    #[cfg(target_os = "android")]
    app: AppHandle,
}

impl Writer {
    /// Gets ready to change these songs. On a phone this is where Android asks the person, once
    /// for all of them; saying no is an error and nothing has been touched.
    #[allow(unused_variables)]
    pub fn new(app: &AppHandle, phones_own: Vec<std::path::PathBuf>) -> Result<Writer, Fail> {
        #[cfg(target_os = "android")]
        return Ok(Writer { links: android::ask_to_change(app, phones_own)?, app: app.clone() });
        #[cfg(not(target_os = "android"))]
        Ok(Writer {})
    }

    pub fn edit(&self, path: &Path, change: &Change) -> Result<(), String> {
        #[cfg(target_os = "android")]
        if let Some(link) = self.links.get(path) {
            let link = link.as_deref().ok_or("the phone doesn't list this song any more")?;
            return library::edit_tags_through(path, change, &android::safe(&self.app), &mut |from| android::put(&self.app, from, link));
        }
        library::edit_tags(path, change)
    }

    /// Tells the phone's music list about these, so other players show the new names too.
    #[allow(unused_variables)]
    pub fn done(self, paths: Vec<std::path::PathBuf>) {
        #[cfg(target_os = "android")]
        android::changed(&self.app, paths);
    }
}

/// Android counts voice notes, game sounds and the like as music when they sit in the wrong
/// folder. Shorter than this (milliseconds) isn't a song. 0 is a length Android doesn't know.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn long_enough(ms: i64) -> bool {
    ms <= 0 || ms >= 30_000
}

#[cfg(test)]
#[test]
fn clips_are_not_songs() {
    assert!(!long_enough(4_000) && !long_enough(29_999));
    assert!(long_enough(30_000) && long_enough(200_000) && long_enough(0));
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use crate::commands::fail;
    use crate::state::AppState;
    use serde::{de::DeserializeOwned, Deserialize, Serialize};

    /// How many songs Android takes in one question.
    const AT_ONCE: usize = 2000;

    #[derive(Deserialize)]
    struct Answer {
        allowed: bool,
    }
    #[derive(Deserialize)]
    struct Song {
        uri: String,
        path: PathBuf,
        ms: i64,
    }
    #[derive(Deserialize)]
    struct Songs {
        songs: Vec<Song>,
    }

    fn call<T: DeserializeOwned>(app: &AppHandle, command: &str, args: impl Serialize) -> Result<T, Fail> {
        let music = app.try_state::<Music<tauri::Wry>>().ok_or_else(|| fail("the phone's music isn't there"))?;
        music.0.run_mobile_plugin(command, args).map_err(|e| fail(e.to_string()))
    }

    /// Where a song's whole copy waits while the song itself is written.
    pub fn safe(app: &AppHandle) -> PathBuf {
        app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir()).join("safe-copies")
    }

    pub fn put(app: &AppHandle, from: &Path, link: &str) -> Result<(), String> {
        crate::phone::copy_out(app, from, Path::new(link)).map_err(|e| e.message)
    }

    fn list(app: &AppHandle) -> Result<Vec<Song>, Fail> {
        Ok(call::<Songs>(app, "songs", ())?.songs)
    }

    pub fn catch_up(app: &AppHandle, ask: bool) -> Result<Option<LibraryView>, Fail> {
        if !call::<Answer>(app, if ask { "allow" } else { "allowed" }, ())?.allowed {
            return if ask {
                Err(fail("Sono can't see your music without your OK. If Android doesn't ask again: phone Settings → Apps → Sono → Permissions → Music and audio → Allow"))
            } else {
                Ok(None)
            };
        }
        let songs = list(app)?;
        mend(app, &songs);
        let st = app.state::<AppState>();
        let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
        let mut lib = st.library.lock().unwrap().clone();
        let changed = lib.set_files(songs.into_iter().filter(|s| long_enough(s.ms)).map(|s| s.path).collect());
        if changed {
            lib.save(&st.lib_path).map_err(|e| fail(format!("couldn't save the library: {e}")))?;
            *st.library.lock().unwrap() = lib;
            crate::web::note_library(app);
            st.covers.lock().unwrap().clear();
        }
        Ok((changed || ask).then(|| crate::commands::view(&st)))
    }

    /// Songs Sono was stopped in the middle of writing (the phone died, say) go back to how they
    /// were. Android asks first, like for any change.
    fn mend(app: &AppHandle, songs: &[Song]) {
        // once each time Sono opens: a No is a No until then
        static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if ASKED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let safe = safe(app);
        let broken: Vec<(PathBuf, String)> = library::half_written(&safe)
            .into_iter()
            .filter_map(|p| songs.iter().find(|s| s.path == p).map(|s| (p, s.uri.clone())))
            .collect();
        if broken.is_empty() || !allowed_to_change(app, broken.iter().map(|b| b.1.clone()).collect()).unwrap_or(false) {
            return;
        }
        for (path, link) in &broken {
            if let Err(e) = library::put_back(path, &safe, &mut |from| put(app, from, link)) {
                eprintln!("sono: couldn't put a song back: {e}");
            }
        }
        changed(app, broken.into_iter().map(|b| b.0).collect());
    }

    fn allowed_to_change(app: &AppHandle, uris: Vec<String>) -> Result<bool, Fail> {
        #[derive(Serialize)]
        struct Change<'a> {
            uris: &'a [String],
        }
        for uris in uris.chunks(AT_ONCE) {
            if !call::<Answer>(app, "allowChanges", Change { uris })?.allowed {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn ask_to_change(app: &AppHandle, paths: Vec<PathBuf>) -> Result<HashMap<PathBuf, Option<String>>, Fail> {
        if paths.is_empty() {
            return Ok(HashMap::new());
        }
        let mut uris: HashMap<PathBuf, String> = list(app)?.into_iter().map(|s| (s.path, s.uri)).collect();
        let links: HashMap<PathBuf, Option<String>> = paths.into_iter().map(|p| { let u = uris.remove(&p); (p, u) }).collect();
        if !allowed_to_change(app, links.values().flatten().cloned().collect())? {
            return Err(fail("Nothing was changed: Android needs you to tap Allow first"));
        }
        Ok(links)
    }

    pub fn changed(app: &AppHandle, paths: Vec<PathBuf>) {
        #[derive(Serialize)]
        struct Changed {
            paths: Vec<PathBuf>,
        }
        let _ = call::<serde_json::Value>(app, "changed", Changed { paths });
    }
}

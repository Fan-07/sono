//! What's different on phones (Android, later iOS).
//!
//! Phones don't hand apps file paths. The file picker gives back `content://` links, and a
//! "save as" gives a link to write into. Sono's own code (decoding, hiding, the library)
//! wants real files, so a picked file is copied into the app's own storage first, and a
//! saved file is written to a temporary file and then copied into the link.
//! On desktops every function here passes paths straight through.

use std::path::{Path, PathBuf};

use tauri::AppHandle;
#[cfg(mobile)]
use tauri::Manager;

use crate::commands::{Fail, blocking, fail};

/// Where songs live on a phone: inside Sono's own storage, so nothing needs a storage
/// permission and uninstalling Sono leaves nothing behind. Discover's downloads go in
/// `Music/Sono`, songs added from the phone in `Music/Added`.
#[cfg(mobile)]
pub fn music_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("sono"))
        .join("Music")
}

/// Whether this is a phone's link rather than a path.
pub fn is_link(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with("content://") || s.starts_with("file://")
}

/// A picked file as a real path Sono can read (copied into the cache on phones).
pub async fn local_one(app: &AppHandle, p: PathBuf) -> Result<PathBuf, Fail> {
    if !is_link(&p) {
        return Ok(p);
    }
    let app = app.clone();
    blocking(move || copy_in(&app, &p, None)).await
}

/// [`local_one`] for several files.
pub async fn local_all(app: &AppHandle, paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, Fail> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        out.push(local_one(app, p).await?);
    }
    Ok(out)
}

/// Write something to `out`: straight there on desktops; on phones, when `out` is a link
/// from the save dialog, to a temporary file that is then copied into the link.
pub fn save_to<T>(
    app: &AppHandle,
    out: &Path,
    write: impl FnOnce(&Path) -> Result<T, Fail>,
) -> Result<T, Fail> {
    if !is_link(out) {
        return write(out);
    }
    #[cfg(mobile)]
    {
        let tmp = app
            .path()
            .app_cache_dir()
            .map_err(|e| fail(e.to_string()))?
            .join("saving");
        std::fs::create_dir_all(&tmp).map_err(|e| fail(format!("couldn't save ({e})")))?;
        let tmp = tmp.join("out.tmp");
        let r = write(&tmp)?;
        let copied = copy_out(app, &tmp, out);
        let _ = std::fs::remove_file(&tmp);
        copied?;
        Ok(r)
    }
    #[cfg(desktop)]
    {
        let _ = (app, write);
        Err(fail("that isn't a place Sono can save to"))
    }
}

/// Copy a picked file into Sono's storage. With `into`, it goes in that folder under its own
/// name (adding songs to the library); without, into a cache folder that's reused if the same
/// file is picked again.
#[cfg(mobile)]
fn copy_in(app: &AppHandle, link: &Path, into: Option<&Path>) -> Result<PathBuf, Fail> {
    use tauri_plugin_fs::{FsExt, OpenOptions};

    let uri = link.to_string_lossy().into_owned();
    let file_path: tauri_plugin_fs::FilePath = uri
        .parse()
        .map_err(|_| fail("Sono couldn't open that file"))?;
    let mut opts = OpenOptions::new();
    opts.read(true);
    let mut src = app
        .fs()
        .open(file_path, opts)
        .map_err(|e| fail(format!("Sono couldn't open that file ({e})")))?;

    let mut head = [0u8; 16];
    let got = {
        use std::io::{Read, Seek};
        let n = src.read(&mut head).unwrap_or(0);
        let _ = src.seek(std::io::SeekFrom::Start(0));
        n
    };
    let name = name_of(&src)
        .or_else(|| {
            sniff(&head[..got]).map(|ext| {
                format!(
                    "{} {}.{ext}",
                    if into.is_some() { "Song" } else { "file" },
                    short_hash(&uri)
                )
            })
        })
        .unwrap_or_else(|| format!("file {}", short_hash(&uri)));

    let to = match into {
        Some(dir) => free_name(dir, &name),
        None => {
            let dir = app
                .path()
                .app_cache_dir()
                .map_err(|e| fail(e.to_string()))?
                .join("picked")
                .join(short_hash(&uri));
            let to = dir.join(&name);
            if to.is_file() {
                return Ok(to);
            }
            to
        }
    };
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| fail(format!("couldn't make room for it ({e})")))?;
    }
    let part = to.with_extension("part");
    let copied = std::fs::File::create(&part).and_then(|mut f| std::io::copy(&mut src, &mut f));
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&part);
        return Err(fail(format!("couldn't copy that file ({e})")));
    }
    std::fs::rename(&part, &to).map_err(|e| fail(format!("couldn't copy that file ({e})")))?;
    Ok(to)
}

#[cfg(desktop)]
fn copy_in(_app: &AppHandle, link: &Path, _into: Option<&Path>) -> Result<PathBuf, Fail> {
    // desktops only send links for local files
    let s = link.to_string_lossy();
    Ok(PathBuf::from(s.strip_prefix("file://").unwrap_or(&s)))
}

#[cfg(mobile)]
fn copy_out(app: &AppHandle, from: &Path, link: &Path) -> Result<(), Fail> {
    use tauri_plugin_fs::{FsExt, OpenOptions};
    let file_path: tauri_plugin_fs::FilePath = link
        .to_string_lossy()
        .parse()
        .map_err(|_| fail("Sono couldn't save there"))?;
    let mut opts = OpenOptions::new();
    opts.write(true).truncate(true).create(true);
    let mut dst = app
        .fs()
        .open(file_path, opts)
        .map_err(|e| fail(format!("Sono couldn't save there ({e})")))?;
    let mut src = std::fs::File::open(from).map_err(|e| fail(format!("couldn't save ({e})")))?;
    std::io::copy(&mut src, &mut dst).map_err(|e| fail(format!("couldn't save ({e})")))?;
    Ok(())
}

/// The picked file's real name. Android hands over an open file, and for files on the phone's
/// storage the system can say which file that is.
#[cfg(mobile)]
fn name_of(f: &std::fs::File) -> Option<String> {
    use std::os::fd::AsRawFd;
    let real = std::fs::read_link(format!("/proc/self/fd/{}", f.as_raw_fd())).ok()?;
    let name = real.file_name()?.to_string_lossy().into_owned();
    // pipes and sockets ("pipe:[1234]") aren't names
    (name.contains('.') && !name.contains(':') && !name.starts_with('.')).then_some(name)
}

/// A file type guessed from its first bytes, for files the phone won't name.
#[cfg_attr(desktop, allow(dead_code))] // used on phones (and in the tests)
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    Some(match head {
        [b'I', b'D', b'3', ..] => "mp3",
        [0xFF, b, ..] if b & 0xE0 == 0xE0 => "mp3",
        [b'f', b'L', b'a', b'C', ..] => "flac",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'A',
            b'V',
            b'E',
            ..,
        ] => "wav",
        [b'O', b'g', b'g', b'S', ..] => "ogg",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "m4a",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        _ => return None,
    })
}

/// Eight hex digits that stay the same for the same link.
#[cfg_attr(desktop, allow(dead_code))] // used on phones (and in the tests)
pub fn short_hash(s: &str) -> String {
    // FNV-1a: tiny, and the same on every run (unlike std's hasher)
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// `dir/name`, or `dir/name (2).ext` and so on if that's taken.
#[cfg_attr(desktop, allow(dead_code))] // used on phones (and in the tests)
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|i| dir.join(format!("{stem} ({i}){ext}")))
        .find(|c| !c.exists())
        .unwrap()
}

/// Phones: add songs picked from the phone to the library. They're copied into Sono's own
/// Music folder, which the library then reads.
#[tauri::command]
pub async fn library_import(
    app: AppHandle,
    paths: Vec<PathBuf>,
) -> Result<crate::commands::LibraryView, Fail> {
    #[cfg(mobile)]
    {
        let music = music_dir(&app);
        let added = music.join("Added");
        let a = app.clone();
        let copied = blocking(move || {
            let mut n = 0;
            for p in paths {
                if is_link(&p) {
                    copy_in(&a, &p, Some(&added))?;
                } else if p.is_file() {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    std::fs::create_dir_all(&added).map_err(|e| fail(e.to_string()))?;
                    std::fs::copy(&p, free_name(&added, &name))
                        .map_err(|e| fail(format!("couldn't copy {name} ({e})")))?;
                } else {
                    continue;
                }
                n += 1;
            }
            Ok(n)
        })
        .await?;
        if copied == 0 {
            return Err(fail("none of those could be added"));
        }
        crate::commands::library_add_folder(app, music).await
    }
    #[cfg(desktop)]
    {
        // desktops add folders in place instead; add each file's folder
        let mut dirs: Vec<PathBuf> = paths
            .iter()
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect();
        dirs.dedup();
        let mut last = None;
        for d in dirs {
            last = Some(crate::commands::library_add_folder(app.clone(), d).await?);
        }
        last.ok_or_else(|| fail("choose some songs to add"))
    }
}

/// Opens a web page (or a download) in the phone's browser.
#[cfg(mobile)]
pub fn open_url(app: &AppHandle, url: &str) -> Result<(), Fail> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| fail(format!("couldn't open the browser ({e})")))
}

/// How much room Sono takes on a phone.
#[derive(serde::Serialize, Debug, Default, PartialEq)]
pub struct Storage {
    /// Songs added from the phone or downloaded in Discover.
    songs: u64,
    song_count: usize,
    /// Recently streamed songs, kept so they start at once next time.
    cache: u64,
}

fn folder_size(dir: &Path) -> (u64, usize) {
    let mut total = (0u64, 0usize);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return total;
    };
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            let (b, n) = folder_size(&e.path());
            total.0 += b;
            total.1 += n;
        } else {
            total.0 += m.len();
            total.1 += 1;
        }
    }
    total
}

fn stream_cache(app: &AppHandle) -> Option<PathBuf> {
    use tauri::Manager as _;
    // where WebState keeps it
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("stream-cache"))
}

#[cfg(mobile)]
fn own_music(app: &AppHandle) -> PathBuf {
    music_dir(app)
}

#[cfg(desktop)]
fn own_music(app: &AppHandle) -> PathBuf {
    use tauri::Manager as _;
    // desktops: only what Discover downloaded counts as Sono's own
    app.path().audio_dir().unwrap_or_default().join("Sono")
}

#[tauri::command]
pub async fn storage_info(app: AppHandle) -> Result<Storage, Fail> {
    blocking(move || {
        let (songs, song_count) = folder_size(&own_music(&app));
        let cache = stream_cache(&app).map(|d| folder_size(&d).0).unwrap_or(0);
        Ok(Storage {
            songs,
            song_count,
            cache,
        })
    })
    .await
}

/// Empty the stream cache. Songs saved for offline stay.
#[tauri::command]
pub async fn storage_clear_cache(app: AppHandle) -> Result<Storage, Fail> {
    let a = app.clone();
    blocking(move || {
        if let Some(dir) = stream_cache(&a) {
            let _ = std::fs::remove_dir_all(&dir);
        }
        Ok(())
    })
    .await?;
    storage_info(app).await
}

/// Delete a song Sono keeps itself (added from the phone, or downloaded) and drop it from the
/// library. Refuses anything outside Sono's own Music folder: your other files are never touched.
#[tauri::command]
pub async fn library_delete_own(
    app: AppHandle,
    path: PathBuf,
) -> Result<crate::commands::LibraryView, Fail> {
    let own = own_music(&app);
    if !is_inside(&path, &own) {
        return Err(fail("Sono only deletes songs it saved itself"));
    }
    blocking(move || {
        std::fs::remove_file(&path).map_err(|e| fail(format!("couldn't delete it ({e})")))
    })
    .await?;
    crate::commands::library_rescan(app).await
}

/// Whether `path` is inside `dir` (after resolving `..` and links, so no tricks get out).
pub fn is_inside(path: &Path, dir: &Path) -> bool {
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(p), Ok(d)) => p.starts_with(&d) && p != d,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_told_apart_from_paths() {
        assert!(is_link(Path::new(
            "content://com.android.providers.media.documents/document/audio%3A12"
        )));
        assert!(!is_link(Path::new("/home/fawn/Music/song.mp3")));
        assert!(!is_link(Path::new("C:\\Music\\song.mp3")));
    }

    #[test]
    fn sniffs_common_files() {
        assert_eq!(sniff(b"ID3\x04\0\0\0\0\0\0"), Some("mp3"));
        assert_eq!(sniff(b"fLaC\0\0\0\x22"), Some("flac"));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), Some("wav"));
        assert_eq!(sniff(b"OggS\0\x02"), Some("ogg"));
        assert_eq!(sniff(b"\0\0\0\x20ftypM4A "), Some("m4a"));
        assert_eq!(sniff(b"hello there"), None);
    }

    #[test]
    fn hashes_are_stable() {
        assert_eq!(short_hash("content://a"), short_hash("content://a"));
        assert_ne!(short_hash("content://a"), short_hash("content://b"));
        assert_eq!(short_hash("").len(), 8);
    }

    #[test]
    fn only_files_inside_the_folder_count_as_inside() {
        let dir = std::env::temp_dir().join(format!("sono-inside-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Music/Added")).unwrap();
        std::fs::write(dir.join("Music/Added/a.mp3"), b"x").unwrap();
        std::fs::write(dir.join("elsewhere.mp3"), b"x").unwrap();
        let music = dir.join("Music");
        assert!(is_inside(&music.join("Added/a.mp3"), &music));
        assert!(!is_inside(&dir.join("elsewhere.mp3"), &music));
        assert!(!is_inside(&music.join("Added/../../elsewhere.mp3"), &music));
        assert!(!is_inside(&music, &music));
        assert!(!is_inside(&music.join("missing.mp3"), &music));
        assert_eq!(folder_size(&music), (1, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn taken_names_get_a_number() {
        let dir = std::env::temp_dir().join(format!("sono-phone-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.mp3"), b"x").unwrap();
        std::fs::write(dir.join("a (2).mp3"), b"x").unwrap();
        assert_eq!(free_name(&dir, "b.mp3"), dir.join("b.mp3"));
        assert_eq!(free_name(&dir, "a.mp3"), dir.join("a (3).mp3"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

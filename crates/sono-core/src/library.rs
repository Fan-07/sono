//! The music library: folders you add are scanned for audio and their tags.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lofty::prelude::*;
use serde::{Deserialize, Serialize};

use crate::audio::is_audio_path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    pub track_no: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u16>,
    pub duration: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub tracks: Vec<String>,
    pub duration: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub folders: Vec<PathBuf>,
    pub tracks: Vec<Track>,
}

/// Replace the file at `path` with `bytes` all at once: written beside it under a name no
/// other writer uses, then renamed over it.
pub fn write_replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Short stable id from a string (FNV-1a).
pub fn id_of(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().replace('_', " "))
        .unwrap_or_default()
}

/// Read one file's tags. Files without tags still get sensible names from the path.
pub fn read_track(path: &Path) -> Track {
    let tagged = lofty::read_from_path(path).ok();
    let tag = tagged
        .as_ref()
        .and_then(|t| t.primary_tag().or_else(|| t.first_tag()));
    let get = |f: fn(&lofty::tag::Tag) -> Option<std::borrow::Cow<'_, str>>| {
        tag.and_then(f)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned());
    let title = get(|t| t.title()).unwrap_or_else(|| stem(path));
    let artist = get(|t| t.artist()).unwrap_or_else(|| "Unknown artist".into());
    let album = get(|t| t.album())
        .or(folder)
        .unwrap_or_else(|| "Unknown album".into());
    let album_artist = tag
        .and_then(|t| t.get_string(lofty::tag::ItemKey::AlbumArtist))
        .map(str::to_string)
        .unwrap_or_else(|| artist.clone());
    let album_id = id_of(&format!(
        "{}\u{1}{}",
        album.to_lowercase(),
        album_artist.to_lowercase()
    ));
    Track {
        id: id_of(&path.to_string_lossy()),
        path: path.to_path_buf(),
        title,
        artist,
        album,
        album_id,
        track_no: tag.and_then(|t| t.track()),
        disc: tag.and_then(|t| t.disk()),
        year: tag.and_then(|t| t.date()).map(|d| d.year),
        duration: tagged
            .map(|t| t.properties().duration().as_secs_f64())
            .unwrap_or(0.0),
    }
}

/// Read tags for many files, spread over the machine's cores. Keeps the input order.
fn read_all(paths: &[PathBuf]) -> Vec<Track> {
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(16);
    if paths.len() < 64 || threads < 2 {
        return paths.iter().map(|p| read_track(p)).collect();
    }
    let chunk = paths.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = paths
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|p| read_track(p)).collect::<Vec<_>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

impl Library {
    /// Rescan every folder. Tags are read on all cores, since that's where the time goes.
    pub fn scan(&mut self) {
        let paths: Vec<PathBuf> = self
            .folders
            .iter()
            .flat_map(|f| {
                walkdir::WalkDir::new(f)
                    .follow_links(true)
                    .into_iter()
                    .filter_map(Result::ok)
            })
            // a name that isn't valid text (rare, from very old disks or zips) can't be written
            // to library.json; one such file used to stop a whole folder from being added
            .filter(|e| {
                e.file_type().is_file() && is_audio_path(e.path()) && e.path().to_str().is_some()
            })
            .map(|e| e.into_path())
            .collect();
        // folders inside folders you've added find the same files twice: keep each once
        let mut seen = std::collections::HashSet::new();
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| seen.insert(p.clone()))
            .collect();
        let mut tracks = read_all(&paths);
        tracks.sort_by_cached_key(|t| {
            (
                t.artist.to_lowercase(),
                t.album.to_lowercase(),
                t.disc,
                t.track_no,
                t.title.to_lowercase(),
            )
        });
        self.tracks = tracks;
    }

    pub fn add_folder(&mut self, folder: PathBuf) {
        if !self.folders.contains(&folder) {
            self.folders.push(folder);
        }
        self.scan();
    }

    /// Forget a folder. Its songs just drop out; nothing needs reading again (unless another
    /// added folder overlaps it, in which case a rescan sorts it out).
    pub fn remove_folder(&mut self, folder: &Path) {
        self.folders.retain(|f| f != folder);
        let overlaps = self
            .folders
            .iter()
            .any(|f| f.starts_with(folder) || folder.starts_with(f));
        if overlaps {
            self.scan();
        } else {
            self.tracks.retain(|t| !t.path.starts_with(folder));
        }
    }

    pub fn track(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    /// Look up many ids at once (in the order given), without a search per id.
    pub fn tracks_by_ids<'a>(&'a self, ids: &[String]) -> Vec<&'a Track> {
        let by_id: std::collections::HashMap<&str, &Track> =
            self.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        ids.iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect()
    }

    pub fn albums(&self) -> Vec<Album> {
        let mut map: BTreeMap<String, Album> = BTreeMap::new();
        for t in &self.tracks {
            let a = map.entry(t.album_id.clone()).or_insert_with(|| Album {
                id: t.album_id.clone(),
                title: t.album.clone(),
                artist: t.artist.clone(),
                year: t.year,
                tracks: vec![],
                duration: 0.0,
            });
            a.tracks.push(t.id.clone());
            a.duration += t.duration;
            if a.artist != t.artist && a.tracks.len() > 1 {
                a.artist = "Various artists".into();
            }
        }
        let mut v: Vec<Album> = map.into_values().collect();
        v.sort_by_cached_key(|a| (a.artist.to_lowercase(), a.title.to_lowercase()));
        v
    }

    /// Read library.json. A damaged one is put aside as library.json.broken (instead of being
    /// written over the next time the library saves), and Sono starts with an empty library.
    pub fn load(path: &Path) -> Library {
        let Ok(bytes) = std::fs::read(path) else {
            return Library::default();
        };
        match serde_json::from_slice(&bytes) {
            Ok(lib) => lib,
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("json.broken"));
                Library::default()
            }
        }
    }

    /// Write library.json: to a file of its own first, then moved into place, so a crash or a
    /// second save at the same moment can't leave half a library behind.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let json = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        write_replace(path, &json)
    }
}

/// Cover art: the embedded picture, else cover/folder/front.{jpg,png} beside the file.
/// Returns (bytes, mime type).
pub fn cover(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let sniff = |b: &[u8]| {
        if b.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else {
            "image/jpeg"
        }
    };
    if let Ok(t) = lofty::read_from_path(path) {
        for tag in t.tags() {
            if let Some(p) = tag.pictures().first() {
                return Some((p.data().to_vec(), sniff(p.data())));
            }
        }
    }
    let dir = path.parent()?;
    for name in [
        "cover", "folder", "front", "Cover", "Folder", "Front", "album", "AlbumArt",
    ] {
        for ext in ["jpg", "jpeg", "png"] {
            if let Ok(b) = std::fs::read(dir.join(format!("{name}.{ext}"))) {
                return Some((b.clone(), sniff(&b)));
            }
        }
    }
    None
}

/// Cover art scaled down to at most `px` on its longest side, as JPEG. Small enough to
/// hand to an interface many times over.
pub fn cover_thumb(path: &Path, px: u32) -> Option<Vec<u8>> {
    let (bytes, _) = cover(path)?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = if img.width().max(img.height()) > px {
        img.thumbnail(px, px)
    } else {
        img
    };
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_folders_and_groups_albums() {
        let dir = std::env::temp_dir().join(format!("sono-lib-{}", std::process::id()));
        let album = dir.join("Night Drive");
        std::fs::create_dir_all(&album).unwrap();
        let a = crate::audio::Audio::new(8000, 1, vec![0.0; 8000]);
        crate::audio::write_wav(&album.join("01_first_song.wav"), &a, 16).unwrap();
        crate::audio::write_wav(&album.join("02_second_song.wav"), &a, 16).unwrap();
        std::fs::write(album.join("notes.txt"), "not audio").unwrap();
        std::fs::write(album.join("cover.png"), [0x89, b'P', b'N', b'G', 0, 0]).unwrap();

        let mut lib = Library::default();
        lib.add_folder(dir.clone());
        assert_eq!(lib.tracks.len(), 2);
        assert_eq!(lib.tracks[0].title, "01 first song");
        assert_eq!(lib.tracks[0].album, "Night Drive");
        assert!((lib.tracks[0].duration - 1.0).abs() < 0.01);
        let albums = lib.albums();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].tracks.len(), 2);
        assert_eq!(cover(&lib.tracks[0].path).unwrap().1, "image/png");

        let saved = dir.join("lib.json");
        lib.save(&saved).unwrap();
        assert_eq!(Library::load(&saved).tracks, lib.tracks);
        lib.remove_folder(&dir);
        assert!(lib.tracks.is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn nested_folders_dont_double_songs_and_odd_names_dont_block_saving() {
        let dir = std::env::temp_dir().join(format!("sono-nest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inner = dir.join("Album");
        std::fs::create_dir_all(&inner).unwrap();
        let a = crate::audio::Audio::new(8000, 1, vec![0.0; 800]);
        // same tags (none), so they sort side by side only by luck: the old dedup missed these
        crate::audio::write_wav(&inner.join("song.wav"), &a, 16).unwrap();
        crate::audio::write_wav(&dir.join("song.wav"), &a, 16).unwrap();
        // a name that isn't valid UTF-8 (old Linux disks have these). A Mac's own disks refuse
        // to even create one, so there's nothing to test there
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            use std::os::unix::ffi::OsStrExt;
            let odd = std::ffi::OsStr::from_bytes(b"caf\xe9.wav");
            crate::audio::write_wav(&inner.join(odd), &a, 16).unwrap();
        }
        let mut lib = Library {
            folders: vec![dir.clone(), inner.clone()],
            tracks: vec![],
        };
        lib.scan();
        assert_eq!(
            lib.tracks.len(),
            2,
            "each file once, and the unreadable name left out"
        );
        lib.save(&dir.join("lib.json"))
            .expect("saves despite the odd name");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_damaged_library_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("sono-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("library.json");
        std::fs::write(&f, b"{\"folders\": [\"/mus").unwrap();
        assert!(Library::load(&f).folders.is_empty());
        assert!(
            dir.join("library.json.broken").exists(),
            "not lost: the next save would have overwritten it"
        );
        assert!(Library::load(&dir.join("missing.json")).tracks.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saving_twice_at_once_leaves_a_whole_file() {
        let dir = std::env::temp_dir().join(format!("sono-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("library.json");
        let big = Library {
            folders: (0..2000)
                .map(|i| PathBuf::from(format!("/music/{i}")))
                .collect(),
            tracks: vec![],
        };
        std::thread::scope(|sc| {
            for _ in 0..4 {
                sc.spawn(|| big.save(&f).unwrap());
            }
        });
        assert_eq!(Library::load(&f).folders.len(), 2000);
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "no temp files left"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn batch_lookup_keeps_order_and_skips_unknown_ids() {
        let t = |id: &str| Track {
            id: id.into(),
            path: PathBuf::from(format!("/m/{id}.mp3")),
            title: id.into(),
            artist: String::new(),
            album: String::new(),
            album_id: String::new(),
            track_no: None,
            disc: None,
            year: None,
            duration: 1.0,
        };
        let lib = Library {
            folders: vec![],
            tracks: vec![t("a"), t("b"), t("c")],
        };
        let ids: Vec<String> = ["c", "zzz", "a"].iter().map(|s| s.to_string()).collect();
        let got: Vec<&str> = lib
            .tracks_by_ids(&ids)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(got, ["c", "a"]);
    }

    #[test]
    fn removing_a_folder_drops_its_songs_without_rescanning() {
        let t = |p: &str| Track {
            id: p.into(),
            path: PathBuf::from(p),
            title: p.into(),
            artist: String::new(),
            album: String::new(),
            album_id: String::new(),
            track_no: None,
            disc: None,
            year: None,
            duration: 1.0,
        };
        // folders that don't exist on disk: a rescan would empty the list, a filter won't
        let mut lib = Library {
            folders: vec![PathBuf::from("/nope/a"), PathBuf::from("/nope/b")],
            tracks: vec![t("/nope/a/1.mp3"), t("/nope/b/2.mp3"), t("/nope/ab/3.mp3")],
        };
        lib.remove_folder(Path::new("/nope/a"));
        let left: Vec<&str> = lib.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            left,
            ["/nope/b/2.mp3", "/nope/ab/3.mp3"],
            "only songs inside /nope/a go (not /nope/ab)"
        );
    }

    #[test]
    fn parallel_tag_reading_keeps_every_file_in_order() {
        let dir = std::env::temp_dir().join(format!("sono-par-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<PathBuf> = (0..200)
            .map(|i| dir.join(format!("{i:03} song.wav")))
            .collect();
        let a = crate::audio::Audio {
            sample_rate: 8000,
            channels: 1,
            samples: vec![0.0; 800],
        };
        for p in &paths {
            crate::audio::write_wav(p, &a, 16).unwrap();
        }
        let tracks = read_all(&paths);
        assert_eq!(tracks.len(), 200);
        assert!(tracks.iter().zip(&paths).all(|(t, p)| &t.path == p));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

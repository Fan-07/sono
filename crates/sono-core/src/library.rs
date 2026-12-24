//! The music library: folders you add are scanned for audio and their tags.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag};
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
    /// Who the album belongs to, when the file says so (empty: the same as the artist).
    #[serde(default)]
    pub album_artist: String,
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
    /// Single songs that aren't in one of the folders: the ones a phone says it has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PathBuf>,
    pub tracks: Vec<Track>,
}

/// Replace the file at `path` with `bytes` all at once: written beside it under a name no
/// other writer uses, then renamed over it.
pub fn write_replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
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
    path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default()
}

/// Read one file's tags. Files without tags still get sensible names from the path.
pub fn read_track(path: &Path) -> Track {
    let tagged = lofty::read_from_path(path).ok();
    let tag = tagged.as_ref().and_then(|t| t.primary_tag().or_else(|| t.first_tag()));
    let get = |f: fn(&lofty::tag::Tag) -> Option<std::borrow::Cow<'_, str>>| {
        tag.and_then(f).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let folder = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned());
    let title = get(|t| t.title()).unwrap_or_else(|| stem(path));
    let artist = get(|t| t.artist()).unwrap_or_else(|| "Unknown artist".into());
    let album = get(|t| t.album()).or(folder).unwrap_or_else(|| "Unknown album".into());
    let album_artist = tag.and_then(|t| t.get_string(ItemKey::AlbumArtist)).map(|s| s.trim().to_string()).unwrap_or_default();
    let owner = if album_artist.is_empty() { &artist } else { &album_artist };
    let album_id = id_of(&format!("{}\u{1}{}", album.to_lowercase(), owner.to_lowercase()));
    Track {
        id: id_of(&path.to_string_lossy()),
        path: path.to_path_buf(),
        title,
        artist,
        album,
        album_id,
        album_artist,
        track_no: tag.and_then(|t| t.track()),
        disc: tag.and_then(|t| t.disk()),
        year: tag.and_then(|t| t.date()).map(|d| d.year),
        duration: tagged.map(|t| t.properties().duration().as_secs_f64()).unwrap_or(0.0),
    }
}

/// What to change in a song's tags. `None` leaves that one as it is.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u16>,
}

impl TagEdit {
    /// Tidied up: spaces trimmed, and an empty box means "leave it alone", never "erase it".
    pub fn cleaned(self) -> TagEdit {
        let t = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        TagEdit {
            title: t(self.title),
            artist: t(self.artist),
            album: t(self.album),
            album_artist: t(self.album_artist),
            genre: t(self.genre),
            year: self.year.filter(|y| (1..=9999).contains(y)),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == TagEdit::default()
    }

    fn apply(&self, tag: &mut Tag) {
        // an album artist that only repeats the artist follows it, or the song would stay
        // filed under the old name
        let follows = match (tag.get_string(ItemKey::AlbumArtist), tag.artist()) {
            (Some(aa), Some(a)) => aa.trim().eq_ignore_ascii_case(a.trim()),
            _ => false,
        };
        if let Some(v) = &self.artist {
            tag.set_artist(v.clone());
            // the separate list of artists some taggers add would still say the old one
            tag.remove_key(ItemKey::TrackArtists);
            if follows && self.album_artist.is_none() {
                tag.insert_text(ItemKey::AlbumArtist, v.clone());
            }
        }
        if let Some(v) = &self.title {
            tag.set_title(v.clone());
        }
        if let Some(v) = &self.album {
            tag.set_album(v.clone());
        }
        if let Some(v) = &self.album_artist {
            tag.insert_text(ItemKey::AlbumArtist, v.clone());
            tag.remove_key(ItemKey::AlbumArtists);
        }
        if let Some(v) = &self.genre {
            tag.set_genre(v.clone());
        }
        if let Some(year) = self.year {
            tag.remove_key(ItemKey::Year);
            tag.set_date(lofty::tag::items::Timestamp { year, ..Default::default() });
        }
    }
}

/// Write new tags into a song's own file. The change is made on a copy beside it, checked,
/// and then swapped in, so a full disk or a crash halfway never leaves a broken song.
/// The music itself isn't touched.
pub fn edit_tags(path: &Path, edit: &TagEdit) -> Result<(), String> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    // (a link stays a link: the song it points to changes)
    let real = std::fs::canonicalize(path).map_err(|_| "the file isn't there any more".to_string())?;
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    if meta.permissions().readonly() {
        return Err("the file is read-only".into());
    }
    let mut file = lofty::read_from_path(&real).map_err(|_| "Sono can't change the info in this kind of file".to_string())?;
    let before = file.properties().duration();
    let main = file.primary_tag_type();
    if file.tag(main).is_none() {
        // start from whatever older kind of tag it has, so nothing it says gets lost
        let mut tag = file.first_tag().cloned().unwrap_or_else(|| Tag::new(main));
        tag.re_map(main);
        file.insert_tag(tag);
    }
    // every kind of tag in the file, so other players don't read an old one
    let kinds: Vec<_> = file.tags().iter().map(|t| t.tag_type()).collect();
    for kind in kinds {
        if let Some(tag) = file.tag_mut(kind) {
            edit.apply(tag);
        }
    }

    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ext = real.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    // (hidden, and not a sound file by name, so a scan at the same moment doesn't pick it up)
    let tmp = real.with_file_name(format!(".sono-edit-{}-{n}.{ext}.tmp", std::process::id()));
    let done = (|| {
        std::fs::copy(&real, &tmp).map_err(|e| format!("couldn't write next to the song ({e})"))?;
        file.save_to_path(&tmp, WriteOptions::default()).map_err(|e| format!("couldn't write the new info ({e})"))?;
        let check = lofty::probe::Probe::open(&tmp)
            .and_then(|p| p.guess_file_type().map_err(Into::into))
            .and_then(|p| p.read())
            .map_err(|_| "the changed file didn't read back right, so the song was left as it was".to_string())?;
        if check.properties().duration().abs_diff(before) > std::time::Duration::from_secs(1) {
            return Err("the changed file didn't read back right, so the song was left as it was".to_string());
        }
        std::fs::rename(&tmp, &real).map_err(|e| format!("couldn't replace the song ({e})"))
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// [`edit_tags`] for a song that can't be swapped for another file, only written over: on
/// phones other apps' songs are like that. `put` writes a file's contents into the song.
///
/// The new version is finished and checked first, in `safe` (a folder of Sono's own), next to a
/// copy of the song as it was. If the writing goes wrong the copy goes back in. If Sono gets
/// stopped halfway, the copy is still there, and [`put_back`] mends the song next time.
pub fn edit_tags_through(path: &Path, edit: &TagEdit, safe: &Path, put: &mut dyn FnMut(&Path) -> Result<(), String>) -> Result<(), String> {
    let dir = safe.join(id_of(&path.to_string_lossy()));
    if dir.join(WAS).exists() {
        // stopped halfway the last time: start from the whole song, not the broken one
        restore(&dir, path, put)?;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let new = dir.join(format!("new.{ext}"));
    let ready = (|| {
        let room = |e: std::io::Error| format!("couldn't make a safe copy first ({e})");
        std::fs::create_dir_all(&dir).map_err(room)?;
        std::fs::copy(path, &new).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "the file isn't there any more".into() } else { room(e) })?;
        let old = dir.join("old.part");
        std::fs::copy(&new, &old).and_then(|_| std::fs::OpenOptions::new().write(true).open(&old)?.sync_all()).map_err(room)?;
        edit_tags(&new, edit)?;
        std::fs::write(dir.join(WHERE), path.to_string_lossy().as_bytes()).map_err(room)?;
        // (its final name last: when it's there, it's whole)
        std::fs::rename(&old, dir.join(WAS)).map_err(room)
    })();
    if let Err(e) = ready {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    match put(&new).and_then(|_| same(&new, path)) {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&dir);
            Ok(())
        }
        Err(e) if same(&dir.join(WAS), path).is_ok() => {
            // it never got as far as changing anything
            let _ = std::fs::remove_dir_all(&dir);
            Err(e)
        }
        Err(e) => {
            restore(&dir, path, put)?;
            Err(format!("{e}, so the song was left as it was"))
        }
    }
}

/// In each song's safe folder: the song as it was, and the path it belongs to.
const WAS: &str = "song-as-it-was";
const WHERE: &str = "where";

/// Songs an edit was stopped in the middle of, that need [`put_back`].
pub fn half_written(safe: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(safe) else { return vec![] };
    rd.flatten()
        .filter(|d| d.path().join(WAS).exists())
        .filter_map(|d| std::fs::read_to_string(d.path().join(WHERE)).ok().map(PathBuf::from))
        .collect()
}

/// Put a half-written song back the way it was.
pub fn put_back(path: &Path, safe: &Path, put: &mut dyn FnMut(&Path) -> Result<(), String>) -> Result<(), String> {
    restore(&safe.join(id_of(&path.to_string_lossy())), path, put)
}

fn restore(dir: &Path, path: &Path, put: &mut dyn FnMut(&Path) -> Result<(), String>) -> Result<(), String> {
    let was = dir.join(WAS);
    if same(&was, path).is_err() {
        put(&was)
            .and_then(|_| same(&was, path))
            .map_err(|e| format!("{e}. Sono kept a whole copy and will put it back the next time it opens"))?;
    }
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

/// Whether two files hold exactly the same bytes.
fn same(a: &Path, b: &Path) -> Result<(), String> {
    use std::io::Read;
    let differ = || "the song didn't take the new info".to_string();
    let open = |p: &Path| std::fs::File::open(p).map_err(|e| format!("couldn't read the song back ({e})"));
    let (mut a, mut b) = (open(a)?, open(b)?);
    if a.metadata().map(|m| m.len()).ok() != b.metadata().map(|m| m.len()).ok() {
        return Err(differ());
    }
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut x).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        b.read_exact(&mut y[..n]).map_err(|_| differ())?;
        if x[..n] != y[..n] {
            return Err(differ());
        }
    }
}

/// Read tags for many files, spread over the machine's cores. Keeps the input order.
fn read_all(paths: &[PathBuf]) -> Vec<Track> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    if paths.len() < 64 || threads < 2 {
        return paths.iter().map(|p| read_track(p)).collect();
    }
    let chunk = paths.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = paths.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(|p| read_track(p)).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

impl Library {
    /// Rescan every folder. Tags are read on all cores, since that's where the time goes.
    pub fn scan(&mut self) {
        let paths: Vec<PathBuf> = self
            .folders
            .iter()
            .flat_map(|f| walkdir::WalkDir::new(f).follow_links(true).into_iter().filter_map(Result::ok))
            // a name that isn't valid text (rare, from very old disks or zips) can't be written
            // to library.json; one such file used to stop a whole folder from being added
            .filter(|e| e.file_type().is_file() && is_audio_path(e.path()) && e.path().to_str().is_some())
            .map(|e| e.into_path())
            .chain(self.files.iter().filter(|p| p.is_file()).cloned())
            .collect();
        // folders inside folders you've added find the same files twice: keep each once
        let mut seen = std::collections::HashSet::new();
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| seen.insert(p.clone())).collect();
        self.tracks = read_all(&paths);
        self.sort();
    }

    /// The phone's own songs, as it lists them now: new ones come in, ones that are gone drop
    /// out, and the rest aren't read again. Returns whether anything changed.
    pub fn set_files(&mut self, files: Vec<PathBuf>) -> bool {
        let files: Vec<PathBuf> = files.into_iter().filter(|p| is_audio_path(p)).collect();
        let was: std::collections::HashSet<PathBuf> = std::mem::take(&mut self.files).into_iter().collect();
        let now: std::collections::HashSet<&PathBuf> = files.iter().collect();
        let have = self.tracks.len();
        self.tracks.retain(|t| !was.contains(&t.path) || now.contains(&t.path));
        let known: std::collections::HashSet<&PathBuf> = self.tracks.iter().map(|t| &t.path).collect();
        let new: Vec<PathBuf> = files.iter().filter(|p| !known.contains(p) && p.is_file()).cloned().collect();
        let changed = !new.is_empty() || self.tracks.len() != have;
        self.tracks.extend(read_all(&new));
        self.files = files;
        self.sort();
        changed
    }

    /// Change the tags of these songs, in their files and here. Returns how many changed, and
    /// (title, why) for each one that couldn't be.
    pub fn edit_tags(&mut self, ids: &[String], edit: &TagEdit) -> (usize, Vec<(String, String)>) {
        self.edit_tags_with(ids, |p| edit_tags(p, edit))
    }

    /// [`Library::edit_tags`], with `write` changing each file.
    pub fn edit_tags_with(&mut self, ids: &[String], mut write: impl FnMut(&Path) -> Result<(), String>) -> (usize, Vec<(String, String)>) {
        let want: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let (mut done, mut failed) = (0, vec![]);
        for t in self.tracks.iter_mut().filter(|t| want.contains(t.id.as_str())) {
            match write(&t.path) {
                Ok(()) => {
                    *t = read_track(&t.path);
                    done += 1;
                }
                Err(why) => failed.push((t.title.clone(), why)),
            }
        }
        self.sort();
        (done, failed)
    }

    fn sort(&mut self) {
        self.tracks.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.album.to_lowercase(), t.disc, t.track_no, t.title.to_lowercase()));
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
        let overlaps = self.folders.iter().any(|f| f.starts_with(folder) || folder.starts_with(f));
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
        let by_id: std::collections::HashMap<&str, &Track> = self.tracks.iter().map(|t| (t.id.as_str(), t)).collect();
        ids.iter().filter_map(|id| by_id.get(id.as_str()).copied()).collect()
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
        let Ok(bytes) = std::fs::read(path) else { return Library::default() };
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
    let sniff = |b: &[u8]| if b.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else { "image/jpeg" };
    if let Ok(t) = lofty::read_from_path(path) {
        for tag in t.tags() {
            if let Some(p) = tag.pictures().first() {
                return Some((p.data().to_vec(), sniff(p.data())));
            }
        }
    }
    let dir = path.parent()?;
    for name in ["cover", "folder", "front", "Cover", "Folder", "Front", "album", "AlbumArt"] {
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
    let img = if img.width().max(img.height()) > px { img.thumbnail(px, px) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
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

    fn song(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        let a = crate::audio::Audio::new(8000, 1, (0..8000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect());
        crate::audio::write_wav(&p, &a, 16).unwrap();
        p
    }

    #[test]
    fn editing_many_songs_changes_the_files_themselves() {
        let dir = std::env::temp_dir().join(format!("sono-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.wav", "b.wav", "c.wav"] {
            song(&dir, n);
        }
        let sound = crate::audio::decode(&dir.join("a.wav")).unwrap().samples;
        let mut lib = Library::default();
        lib.add_folder(dir.clone());
        let ids: Vec<String> = lib.tracks.iter().filter(|t| t.title != "c").map(|t| t.id.clone()).collect();

        let edit = TagEdit { artist: Some(" Mira Vale ".into()), album: Some("Glass Rooms".into()), genre: Some("  ".into()), year: Some(2021), ..Default::default() }.cleaned();
        assert_eq!(edit.genre, None, "an empty box leaves the genre alone");
        assert_eq!(lib.edit_tags(&ids, &edit), (2, vec![]));

        // read again from disk, as another player would
        let a = read_track(&dir.join("a.wav"));
        assert_eq!((a.artist.as_str(), a.album.as_str(), a.year, a.title.as_str()), ("Mira Vale", "Glass Rooms", Some(2021), "a"));
        assert_eq!(read_track(&dir.join("c.wav")).artist, "Unknown artist", "songs that weren't picked stay as they were");
        assert_eq!(lib.albums().iter().filter(|x| x.title == "Glass Rooms").map(|x| x.tracks.len()).collect::<Vec<_>>(), [2]);
        assert_eq!(crate::audio::decode(&dir.join("a.wav")).unwrap().samples, sound, "the music is untouched");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "no leftovers");

        // the album artist follows when it only repeated the artist, and stays when it didn't
        lib.edit_tags(&ids, &TagEdit { album_artist: Some("Mira Vale".into()), ..Default::default() });
        lib.edit_tags(&ids[..1], &TagEdit { artist: Some("Ostrava".into()), ..Default::default() });
        assert_eq!(lib.track(&ids[0]).unwrap().album_artist, "Ostrava");
        lib.edit_tags(&ids[..1], &TagEdit { album_artist: Some("Various Artists".into()), ..Default::default() });
        lib.edit_tags(&ids[..1], &TagEdit { artist: Some("Kalua".into()), ..Default::default() });
        assert_eq!(lib.track(&ids[0]).unwrap().album_artist, "Various Artists");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_song_that_cant_be_changed_is_reported_and_left_alone() {
        let dir = std::env::temp_dir().join(format!("sono-edit-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = song(&dir, "good.wav");
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"not really music").unwrap();
        let mut lib = Library { folders: vec![dir.clone()], files: vec![], tracks: vec![read_track(&good), read_track(&bad), read_track(&dir.join("gone.wav"))] };
        let ids: Vec<String> = lib.tracks.iter().map(|t| t.id.clone()).collect();
        let (done, failed) = lib.edit_tags(&ids, &TagEdit { album: Some("New".into()), ..Default::default() });
        assert_eq!((done, failed.len()), (1, 2));
        assert_eq!(std::fs::read(&bad).unwrap(), b"not really music");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A phone's song: writing over it is the only way to change it.
    #[test]
    fn a_phones_own_song_is_written_over_or_left_whole() {
        let dir = std::env::temp_dir().join(format!("sono-through-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (p, safe) = (song(&dir, "a.wav"), dir.join("safe"));
        let was = std::fs::read(&p).unwrap();
        let sound = crate::audio::decode(&p).unwrap().samples;
        let edit = TagEdit { artist: Some("Mira Vale".into()), ..Default::default() };
        let empty = |d: &Path| std::fs::read_dir(d).map_or(0, |r| r.count()) == 0;

        // the writing stops halfway once: the song goes back to how it was
        let mut tries = 0;
        let mut flaky = |from: &Path| {
            tries += 1;
            let b = std::fs::read(from).unwrap();
            let n = if tries == 1 { b.len() / 2 } else { b.len() };
            std::fs::write(&p, &b[..n]).map_err(|e| e.to_string())
        };
        assert!(edit_tags_through(&p, &edit, &safe, &mut flaky).unwrap_err().contains("left as it was"));
        assert_eq!(std::fs::read(&p).unwrap(), was);
        assert!(empty(&safe) && half_written(&safe).is_empty());

        // it can't be put back either (Sono was stopped): the whole copy waits for next time
        let mut dead = |from: &Path| std::fs::write(&p, &std::fs::read(from).unwrap()[..100]).map_err(|e| e.to_string());
        assert!(edit_tags_through(&p, &edit, &safe, &mut dead).unwrap_err().contains("next time"));
        assert_eq!(half_written(&safe), std::slice::from_ref(&p));
        let mut good = |from: &Path| std::fs::copy(from, &p).map(|_| ()).map_err(|e| e.to_string());
        put_back(&p, &safe, &mut good).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), was);
        assert!(half_written(&safe).is_empty());

        // not allowed to write at all
        assert_eq!(edit_tags_through(&p, &edit, &safe, &mut |_| Err("no".into())), Err("no".into()));
        assert_eq!(std::fs::read(&p).unwrap(), was);

        edit_tags_through(&p, &edit, &safe, &mut good).unwrap();
        assert_eq!(read_track(&p).artist, "Mira Vale");
        assert_eq!(crate::audio::decode(&p).unwrap().samples, sound);
        assert!(empty(&safe));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_phones_songs_come_and_go() {
        let dir = std::env::temp_dir().join(format!("sono-files-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("own")).unwrap();
        let (a, b, own) = (song(&dir, "a.wav"), song(&dir, "b.wav"), song(&dir.join("own"), "c.wav"));
        let mut lib = Library::default();
        lib.add_folder(dir.join("own"));
        assert!(lib.set_files(vec![a.clone(), dir.join("voice.txt")]));
        assert_eq!(lib.tracks.len(), 2);
        assert!(!lib.set_files(vec![a.clone()]), "nothing new");
        assert!(lib.set_files(vec![b.clone()]));
        let mut paths: Vec<_> = lib.tracks.iter().map(|t| t.path.clone()).collect();
        paths.sort();
        assert_eq!(paths, [b, own], "songs in Sono's own folder stay");
        lib.scan();
        assert_eq!(lib.tracks.len(), 2, "a rescan finds them too");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Real MP3, FLAC, Ogg, Opus and M4A files, made with ffmpeg where there is one.
    #[test]
    fn every_common_format_keeps_its_music_and_other_tags() {
        if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("sono-edit-fmt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = song(&dir, "src.wav");
        for ext in ["mp3", "flac", "ogg", "opus", "m4a"] {
            let p = dir.join(format!("x.{ext}"));
            let ok = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-i"])
                .arg(&wav)
                .args(["-ar", "48000", "-metadata", "title=Old title", "-metadata", "artist=Old artist", "-metadata", "album=Old album", "-metadata", "date=1999-05-04", "-metadata", "track=3"])
                .args(if ext == "mp3" { &["-write_id3v1", "1"][..] } else { &[] })
                .args(if ext == "ogg" { &["-c:a", "libvorbis"][..] } else { &[] })
                .arg(&p)
                .status()
                .unwrap()
                .success();
            if !ok {
                continue; // this ffmpeg can't make that format
            }
            // (formats this build can't play are still checked for their tags)
            let sound = crate::audio::decode(&p).ok().map(|a| a.samples.len());
            edit_tags(&p, &TagEdit { album: Some("New album".into()), year: Some(2020), ..Default::default() }).unwrap_or_else(|e| panic!("{ext}: {e}"));
            let t = read_track(&p);
            assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.year, t.track_no), ("Old title", "Old artist", "New album", Some(2020), Some(3)), "{ext}");
            assert_eq!(crate::audio::decode(&p).ok().map(|a| a.samples.len()), sound, "{ext} plays the same");
        }
        std::fs::remove_dir_all(&dir).ok();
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
        let mut lib = Library { folders: vec![dir.clone(), inner.clone()], files: vec![], tracks: vec![] };
        lib.scan();
        assert_eq!(lib.tracks.len(), 2, "each file once, and the unreadable name left out");
        lib.save(&dir.join("lib.json")).expect("saves despite the odd name");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_damaged_library_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("sono-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("library.json");
        std::fs::write(&f, b"{\"folders\": [\"/mus").unwrap();
        assert!(Library::load(&f).folders.is_empty());
        assert!(dir.join("library.json.broken").exists(), "not lost: the next save would have overwritten it");
        assert!(Library::load(&dir.join("missing.json")).tracks.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saving_twice_at_once_leaves_a_whole_file() {
        let dir = std::env::temp_dir().join(format!("sono-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("library.json");
        let big = Library { folders: (0..2000).map(|i| PathBuf::from(format!("/music/{i}"))).collect(), files: vec![], tracks: vec![] };
        std::thread::scope(|sc| {
            for _ in 0..4 {
                sc.spawn(|| big.save(&f).unwrap());
            }
        });
        assert_eq!(Library::load(&f).folders.len(), 2000);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp files left");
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
            album_artist: String::new(),
            track_no: None,
            disc: None,
            year: None,
            duration: 1.0,
        };
        let lib = Library { folders: vec![], files: vec![], tracks: vec![t("a"), t("b"), t("c")] };
        let ids: Vec<String> = ["c", "zzz", "a"].iter().map(|s| s.to_string()).collect();
        let got: Vec<&str> = lib.tracks_by_ids(&ids).iter().map(|t| t.id.as_str()).collect();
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
            album_artist: String::new(),
            track_no: None,
            disc: None,
            year: None,
            duration: 1.0,
        };
        // folders that don't exist on disk: a rescan would empty the list, a filter won't
        let mut lib = Library {
            folders: vec![PathBuf::from("/nope/a"), PathBuf::from("/nope/b")],
            files: vec![],
            tracks: vec![t("/nope/a/1.mp3"), t("/nope/b/2.mp3"), t("/nope/ab/3.mp3")],
        };
        lib.remove_folder(Path::new("/nope/a"));
        let left: Vec<&str> = lib.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(left, ["/nope/b/2.mp3", "/nope/ab/3.mp3"], "only songs inside /nope/a go (not /nope/ab)");
    }

    #[test]
    fn parallel_tag_reading_keeps_every_file_in_order() {
        let dir = std::env::temp_dir().join(format!("sono-par-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<PathBuf> = (0..200).map(|i| dir.join(format!("{i:03} song.wav"))).collect();
        let a = crate::audio::Audio { sample_rate: 8000, channels: 1, samples: vec![0.0; 800] };
        for p in &paths {
            crate::audio::write_wav(p, &a, 16).unwrap();
        }
        let tracks = read_all(&paths);
        assert_eq!(tracks.len(), 200);
        assert!(tracks.iter().zip(&paths).all(|(t, p)| &t.path == p));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

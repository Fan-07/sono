//! The music library: folders you add are scanned for audio and their tags.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::picture::{Picture, PictureType};
use lofty::tag::{ItemKey, Tag, TagType};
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
    hash_of(s.as_bytes())
}

/// The same for any bytes.
pub fn hash_of(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default()
}

/// Where each name in "A, B feat. C" ends. "A & B" and "A x B" stay whole: they're often a
/// band's own name.
fn name_ends(artist: &str) -> Vec<(usize, usize)> {
    // (ascii only, so the places found are the same in the original)
    let low = artist.to_ascii_lowercase();
    let seps = [", ", "; ", " (feat", " [feat", " (ft.", " [ft.", " feat. ", " feat ", " ft. ", " ft ", " featuring "];
    let (mut out, mut from) = (vec![], 0);
    while let Some((at, len)) = seps.iter().filter_map(|s| low[from..].find(s).map(|i| (from + i, s.len()))).min() {
        out.push((at, at + len));
        from = at + len;
    }
    out.push((artist.len(), artist.len()));
    out
}

/// The first name of "A, B feat. C": whose song it is, without the guests. Only for telling
/// albums apart ("Tyler, The Creator" is cut short here too, but the same way every time).
fn lead(artist: &str) -> &str {
    let end = name_ends(artist)[0].0;
    let l = artist[..end].trim();
    if l.is_empty() { artist } else { l }
}

/// The names two artists' lines start with in common: "A, B" and "A, C" give "A".
fn common_names<'a>(a: &'a str, b: &str) -> &'a str {
    if a.eq_ignore_ascii_case(b) {
        return a;
    }
    let (ea, eb) = (name_ends(a), name_ends(b));
    let n = ea.iter().zip(&eb).take_while(|(x, y)| a[..x.0].eq_ignore_ascii_case(&b[..y.0])).count();
    if n == 0 { "" } else { a[..ea[n - 1].0].trim() }
}

/// `names` with one artist called something else, guests and all: renaming A to Z turns
/// "A, B" into "Z, B". None when that artist isn't in it.
pub fn rename_in(names: &str, from: &str, to: &str) -> Option<String> {
    let is = |s: &str| s.trim().to_lowercase() == from.trim().to_lowercase();
    if from.trim().is_empty() {
        return None;
    }
    if is(names) {
        return Some(to.to_string());
    }
    let ends = name_ends(names);
    // every run of names, longest first, since a name can have a comma of its own
    let starts: Vec<usize> = std::iter::once(0).chain(ends.iter().map(|e| e.1)).take(ends.len()).collect();
    for (i, &start) in starts.iter().enumerate() {
        for &(end, _) in ends[i..].iter().rev() {
            let bit = &names[start..end];
            let core = bit.trim_start_matches(['.', ' ']).trim_end_matches([')', ']', ' ']);
            if is(core) {
                let at = start + bit.find(core).unwrap_or(0);
                return Some(format!("{}{to}{}", &names[..at], &names[at + core.len()..]));
            }
        }
    }
    None
}

/// Songs with the same album name whose main artist is the same are one album, whoever the
/// guests on each song are.
fn album_id_of(album: &str, artist: &str, album_artist: &str) -> String {
    let owner = if album_artist.is_empty() { artist } else { album_artist };
    id_of(&format!("{}\u{1}{}", album.to_lowercase(), lead(owner).to_lowercase()))
}

/// What a song that doesn't say who it's by shows as.
pub const UNKNOWN_ARTIST: &str = "Unknown artist";

/// Read one file's tags. Files without tags still get sensible names from the path.
pub fn read_track(path: &Path) -> Track {
    let tagged = lofty::read_from_path(path).ok();
    let tag = tagged.as_ref().and_then(|t| t.primary_tag().or_else(|| t.first_tag()));
    let get = |f: fn(&lofty::tag::Tag) -> Option<std::borrow::Cow<'_, str>>| {
        tag.and_then(f).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let folder = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned());
    let title = get(|t| t.title()).unwrap_or_else(|| stem(path));
    let artist = get(|t| t.artist()).unwrap_or_else(|| UNKNOWN_ARTIST.into());
    let album = get(|t| t.album()).or(folder).unwrap_or_else(|| "Unknown album".into());
    let album_artist = tag.and_then(|t| t.get_string(ItemKey::AlbumArtist)).map(|s| s.trim().to_string()).unwrap_or_default();
    let album_id = album_id_of(&album, &artist, &album_artist);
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

/// The genre written in a file.
pub fn genre(path: &Path) -> Option<String> {
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    tag.genre().map(|g| g.trim().to_string()).filter(|g| !g.is_empty())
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

/// What gets done to a song's tags. The writing around it is the same whatever it is.
pub struct Change(Box<dyn Fn(&mut Tag) + Send>);

impl Change {
    pub fn edit(edit: &TagEdit) -> Change {
        let edit = edit.clone();
        Change(Box::new(move |t| edit.apply(t)))
    }

    /// One artist gets another name; the others on the song stay.
    pub fn artist(from: &str, to: &str) -> Change {
        let (from, to) = (from.to_string(), to.trim().to_string());
        Change(Box::new(move |t| {
            if let Some(v) = t.artist().and_then(|a| rename_in(&a, &from, &to)) {
                t.set_artist(v);
                t.remove_key(ItemKey::TrackArtists);
            }
            if let Some(v) = t.get_string(ItemKey::AlbumArtist).and_then(|a| rename_in(a, &from, &to)) {
                t.insert_text(ItemKey::AlbumArtist, v);
                t.remove_key(ItemKey::AlbumArtists);
            }
        }))
    }

    /// Make the song part of another album: its name, whose it is, its year and its cover
    /// (None: the other album has none, so the song keeps its own).
    pub fn into_album(edit: TagEdit, cover: Option<Vec<u8>>) -> Change {
        let front = cover.and_then(|b| Picture::from_reader(&mut &b[..]).ok()).map(|mut p| {
            p.set_pic_type(PictureType::CoverFront);
            p
        });
        Change(Box::new(move |t| {
            edit.apply(t);
            if let Some(p) = &front {
                set_front(t, vec![p.clone()]);
            }
        }))
    }

    /// Back to how [`before`] found it.
    pub fn back(was: Before, pictures: Vec<(u8, Vec<u8>)>) -> Change {
        let pictures: Vec<Picture> = pictures
            .into_iter()
            .filter_map(|(kind, b)| {
                let mut p = Picture::from_reader(&mut &b[..]).ok()?;
                p.set_pic_type(PictureType::from_u8(kind));
                Some(p)
            })
            .collect();
        Change(Box::new(move |t| {
            for (key, v) in [(ItemKey::AlbumTitle, &was.album), (ItemKey::AlbumArtist, &was.album_artist)] {
                match v {
                    Some(v) => drop(t.insert_text(key, v.clone())),
                    None => t.remove_key(key),
                }
            }
            t.remove_key(ItemKey::Year);
            match was.date.as_deref().and_then(|d| d.parse().ok()) {
                Some(d) => t.set_date(d),
                None => t.remove_date(),
            }
            if was.pictures_changed {
                set_front(t, pictures.clone());
            }
        }))
    }
}

/// Is this the picture shown as the cover? M4A files don't say what a picture is of.
fn is_front(p: &Picture) -> bool {
    matches!(p.pic_type(), PictureType::CoverFront | PictureType::Other)
}

/// Put these in place of the cover, before any other pictures the song has.
fn set_front(tag: &mut Tag, front: Vec<Picture>) {
    if matches!(tag.tag_type(), TagType::Id3v1 | TagType::RiffInfo | TagType::AiffText) {
        return; // these can't hold pictures
    }
    let mut rest = vec![];
    while tag.picture_count() > 0 {
        let p = tag.remove_picture(0);
        if !is_front(&p) {
            rest.push(p);
        }
    }
    front.into_iter().chain(rest).for_each(|p| tag.push_picture(p));
}

/// What a song said before it joined another album, to undo that later.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Before {
    pub path: PathBuf,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub date: Option<String>,
    /// Whether the cover was replaced too; then `pictures` has the old ones: what kind, and
    /// the name they're kept under.
    pub pictures_changed: bool,
    pub pictures: Vec<(u8, String)>,
}

/// Read what [`Change::into_album`] is about to replace. The cover pictures come along whole.
pub fn before(path: &Path) -> (Before, Vec<(u8, Vec<u8>)>) {
    let mut out = Before { path: path.to_path_buf(), ..Default::default() };
    let Ok(file) = lofty::read_from_path(path) else { return (out, vec![]) };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else { return (out, vec![]) };
    out.album = tag.album().map(|a| a.into_owned());
    out.album_artist = tag.get_string(ItemKey::AlbumArtist).map(str::to_string);
    out.date = tag.date().map(|d| d.to_string());
    (out, tag.pictures().iter().filter(|p| is_front(p)).map(|p| (p.pic_type().as_u8(), p.data().to_vec())).collect())
}

/// Albums that became one: enough to take them apart again.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Merge {
    pub id: String,
    /// The album the songs went into, as it was called then.
    pub into: String,
    pub songs: Vec<Before>,
}

/// Write new tags into a song's own file. The change is made on a copy beside it, checked,
/// and then swapped in, so a full disk or a crash halfway never leaves a broken song.
/// The music itself isn't touched.
pub fn edit_tags(path: &Path, change: &Change) -> Result<(), String> {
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
            (change.0)(tag);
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
pub fn edit_tags_through(path: &Path, change: &Change, safe: &Path, put: &mut dyn FnMut(&Path) -> Result<(), String>) -> Result<(), String> {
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
        edit_tags(&new, change)?;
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
        let change = Change::edit(edit);
        self.edit_tags_with(ids, |p| edit_tags(p, &change))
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
        let mut map: BTreeMap<&str, Vec<&Track>> = BTreeMap::new();
        for t in &self.tracks {
            map.entry(&t.album_id).or_default().push(t);
        }
        let mut v: Vec<Album> = map.into_iter().map(|(id, songs)| album(id, songs)).collect();
        v.sort_by_cached_key(|a| (a.artist.to_lowercase(), a.title.to_lowercase()));
        v
    }

    /// Everything needed to put songs into this album: its name, owner and year, and its cover
    /// (from the first of its songs that has one, like the picture Sono shows for it).
    pub fn album_details(&self, id: &str) -> Option<(TagEdit, Option<Vec<u8>>)> {
        let a = self.albums().into_iter().find(|a| a.id == id)?;
        let songs = self.tracks_by_ids(&a.tracks);
        let owner = songs.iter().map(|t| &t.album_artist).find(|x| !x.is_empty()).cloned().unwrap_or(a.artist);
        let edit = TagEdit { album: Some(a.title), album_artist: Some(owner), year: a.year, ..Default::default() };
        Some((edit, self.cover_files(id).iter().find_map(|p| cover(p)).map(|c| c.0)))
    }

    /// The files to look in for an album's cover (or a single song's, by its id), best first.
    pub fn cover_files(&self, id: &str) -> Vec<PathBuf> {
        let mut songs: Vec<&Track> = self.tracks.iter().filter(|t| t.album_id == id || t.id == id).collect();
        songs.sort_by_cached_key(|t| in_album(t));
        songs.into_iter().take(COVER_TRIES).map(|t| t.path.clone()).collect()
    }

    /// Read library.json. A damaged one is put aside as library.json.broken (instead of being
    /// written over the next time the library saves), and Sono starts with an empty library.
    pub fn load(path: &Path) -> Library {
        let Ok(bytes) = std::fs::read(path) else { return Library::default() };
        match serde_json::from_slice::<Library>(&bytes) {
            Ok(mut lib) => {
                // which songs make an album is worked out again, so a newer Sono's better way
                // of telling counts without reading every file again
                for t in &mut lib.tracks {
                    t.album_id = album_id_of(&t.album, &t.artist, &t.album_artist);
                }
                lib
            }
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

/// How many of an album's songs to look at for a cover before deciding it has none.
pub const COVER_TRIES: usize = 4;

/// Where a song comes in its album.
fn in_album(t: &Track) -> (u32, u32, String) {
    (t.disc.unwrap_or(1), t.track_no.unwrap_or(u32::MAX), t.title.to_lowercase())
}

/// One album out of its songs, in the order they play.
fn album(id: &str, mut songs: Vec<&Track>) -> Album {
    let first = songs[0];
    let owner = |t: &Track| if t.album_artist.is_empty() { t.artist.clone() } else { t.album_artist.clone() };
    let mut artist = owner(first);
    for t in &songs[1..] {
        artist = common_names(&artist, &owner(t)).to_string();
    }
    let year = songs.iter().find_map(|t| t.year);
    songs.sort_by_cached_key(|t| in_album(t));
    Album {
        id: id.to_string(),
        title: first.album.clone(),
        artist: if artist.is_empty() { "Various artists".into() } else { artist },
        year,
        duration: songs.iter().map(|t| t.duration).sum(),
        tracks: songs.iter().map(|t| t.id.clone()).collect(),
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

/// [`cover_thumb`], remembered in `dir` between starts: getting the picture out of a song and
/// making it small is what takes the time. A changed file gets a fresh one.
pub fn cover_thumb_kept(path: &Path, px: u32, dir: &Path) -> Option<Vec<u8>> {
    let Ok(meta) = std::fs::metadata(path) else { return cover_thumb(path, px) };
    let when = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    let kept = dir.join(format!("{}.jpg", id_of(&format!("{}\u{1}{}\u{1}{when}\u{1}{px}", path.to_string_lossy(), meta.len()))));
    match std::fs::read(&kept) {
        Ok(b) if !b.is_empty() => return Some(b),
        _ => {}
    }
    let made = cover_thumb(path, px)?;
    let _ = std::fs::create_dir_all(dir).and_then(|_| write_replace(&kept, &made));
    Some(made)
}

/// Keeps the folder of small covers from growing forever: past `most`, the oldest half goes.
pub fn trim_covers(dir: &Path, most: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<_> = rd.flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    if all.len() > most {
        all.sort();
        all.iter().take(all.len() - most / 2).for_each(|f| drop(std::fs::remove_file(&f.1)));
    }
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

    #[test]
    fn guests_dont_split_an_album() {
        let t = |id: &str, artist: &str, album: &str, owner: &str, no: u32| Track {
            id: id.into(), path: format!("/m/{id}.mp3").into(), title: id.into(), artist: artist.into(), album: album.into(),
            album_id: album_id_of(album, artist, owner), album_artist: owner.into(), track_no: Some(no), disc: None, year: None, duration: 1.0,
        };
        let lib = Library { folders: vec![], files: vec![], tracks: vec![
            t("two", "A$AP Rocky, Skepta", "TESTING", "", 2),
            t("one", "A$AP Rocky", "Testing", "", 1),
            t("three", "A$AP Rocky feat. FKA twigs", "TESTING", "A$AP Rocky", 3),
            t("igor", "Tyler, The Creator", "IGOR", "", 1),
            t("igor2", "Tyler, The Creator, Kali Uchis", "IGOR", "", 2),
            t("x", "One", "Hits", "", 1),
            t("y", "Two", "Hits", "", 1),
            t("m1", "One", "Mix", "Various Artists", 1),
            t("m2", "Two", "Mix", "Various Artists", 2),
        ] };
        let all: Vec<(String, String, usize)> = lib.albums().into_iter().map(|a| (a.title, a.artist, a.tracks.len())).collect();
        let is = |t: &str, a: &str, n: usize| (t.to_string(), a.to_string(), n);
        assert_eq!(all, [is("TESTING", "A$AP Rocky", 3), is("Hits", "One", 1), is("Hits", "Two", 1), is("IGOR", "Tyler, The Creator", 2), is("Mix", "Various Artists", 2)]);
        assert_eq!(lib.albums()[0].tracks, ["one", "two", "three"], "in track order, whoever sings");
    }

    #[test]
    fn renaming_an_artist_leaves_the_guests() {
        let to = |names: &str, from: &str| rename_in(names, from, "Zed");
        assert_eq!(to("A$AP Rocky, Skepta", "a$ap rocky").as_deref(), Some("Zed, Skepta"));
        assert_eq!(to("A$AP Rocky, Skepta", "Skepta").as_deref(), Some("A$AP Rocky, Zed"));
        assert_eq!(to("Mira (feat. Skepta)", "Skepta").as_deref(), Some("Mira (feat. Zed)"));
        assert_eq!(to("Tyler, The Creator, Kali Uchis", "Tyler, The Creator").as_deref(), Some("Zed, Kali Uchis"));
        assert_eq!(to("Beyoncé feat. Ünal", "ünal").as_deref(), Some("Beyoncé feat. Zed"));
        assert_eq!(to("Skeptabot", "Skepta"), None);
        assert_eq!(to("Anyone", " "), None);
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
        let edit = Change::edit(&TagEdit { artist: Some("Mira Vale".into()), ..Default::default() });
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
            edit_tags(&p, &Change::edit(&TagEdit { album: Some("New album".into()), year: Some(2020), ..Default::default() })).unwrap_or_else(|e| panic!("{ext}: {e}"));
            let t = read_track(&p);
            assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.year, t.track_no), ("Old title", "Old artist", "New album", Some(2020), Some(3)), "{ext}");
            assert_eq!(crate::audio::decode(&p).ok().map(|a| a.samples.len()), sound, "{ext} plays the same");

            // into another album with its cover, twice, and all the way back
            let small = |c: u8| {
                let mut b = std::io::Cursor::new(vec![]);
                image::RgbImage::from_pixel(8, 8, image::Rgb([c, 0, 0])).write_to(&mut b, image::ImageFormat::Png).unwrap();
                b.into_inner()
            };
            let into = |album: &str, pic: u8| {
                let edit = TagEdit { album: Some(album.into()), album_artist: Some("Owner".into()), year: Some(2001), ..Default::default() };
                edit_tags(&p, &Change::into_album(edit, Some(small(pic)))).unwrap_or_else(|e| panic!("{ext}: {e}"));
            };
            into("First", 10);
            assert_eq!(cover(&p).unwrap().0, small(10), "{ext}");
            let (mut was, pics) = before(&p);
            was.pictures_changed = true;
            into("Second", 200);
            let t = read_track(&p);
            assert_eq!((t.album.as_str(), t.album_artist.as_str(), t.title.as_str()), ("Second", "Owner", "Old title"), "{ext}");
            assert_eq!(cover(&p).unwrap().0, small(200), "{ext}");
            edit_tags(&p, &Change::back(was, pics)).unwrap();
            assert_eq!((read_track(&p).album.as_str(), read_track(&p).year), ("First", Some(2001)), "{ext}");
            assert_eq!(cover(&p).unwrap().0, small(10), "{ext}");
            // back to nothing at all
            edit_tags(&p, &Change::back(Before { pictures_changed: true, ..Default::default() }, vec![])).unwrap();
            let t = read_track(&p);
            assert_eq!((t.album_artist.as_str(), t.year, t.title.as_str()), ("", None, "Old title"), "{ext}");
            assert!(cover(&p).is_none(), "{ext}");
            assert_eq!(crate::audio::decode(&p).ok().map(|a| a.samples.len()), sound, "{ext} still plays the same");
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

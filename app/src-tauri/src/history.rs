//! What you've searched for and what you've played, kept for good (until you clear it).
//!
//! - **Recent searches**, like Spotify's: the songs and artists you picked from search
//!   results, and searches you finished typing, newest first, each once. Every entry can
//!   be removed, or all of them at once.
//! - **Recently played**: every song you've played, newest first, each once, with how
//!   many times. It never expires on its own; "Clear" empties it.
//!
//! Both also teach search what you like (see `sono_core::search::Taste`), and songs you've
//! played online are found by search even offline, while they're still in the cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sono_core::online::WebTrack;
use sono_core::search::{self, ArtistHit, Taste};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{fail, Fail};
use crate::state::QItem;

type Res<T> = Result<T, Fail>;

/// One recent search.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SearchEntry {
    /// "query", "song", "artist" or "local" (one of your own songs).
    pub kind: String,
    /// The words searched for, or the song's / artist's name.
    pub text: String,
    pub track: Option<WebTrack>,
    pub artist: Option<ArtistHit>,
    /// A song of yours: its library id.
    pub local: Option<String>,
    /// Seconds since 1970.
    pub at: u64,
}

impl SearchEntry {
    /// Two entries are "the same" (so only the newest is kept) when they're the same
    /// words, song or artist.
    fn key(&self) -> String {
        match (self.kind.as_str(), &self.track, &self.artist, &self.local) {
            ("song", Some(t), _, _) => format!("song:{}", t.id),
            ("artist", _, Some(a), _) => format!("artist:{}", a.id.clone().unwrap_or_else(|| search::squash(&a.name))),
            ("local", _, _, Some(id)) => format!("local:{id}"),
            _ => format!("query:{}", search::fold(&self.text)),
        }
    }
}

/// A song you've played.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Played {
    pub item: QItem,
    pub plays: u32,
    /// Seconds since 1970, last time it started.
    pub last: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    searches: Vec<SearchEntry>,
    played: Vec<Played>,
}

pub struct History {
    data: Mutex<Data>,
    path: PathBuf,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl History {
    pub fn new(data_dir: &Path) -> History {
        let path = data_dir.join("history.json");
        let data = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        History { data: Mutex::new(data), path }
    }

    fn save(&self, d: &Data) {
        if let Ok(json) = serde_json::to_vec(d) {
            let _ = crate::web::write_atomic(&self.path, &json);
        }
    }

    pub fn add_search(&self, mut e: SearchEntry) {
        if e.kind == "query" && search::fold(&e.text).len() < 2 {
            return;
        }
        e.at = now();
        let key = e.key();
        let mut d = self.data.lock().unwrap();
        d.searches.retain(|x| x.key() != key);
        d.searches.insert(0, e);
        self.save(&d);
    }

    pub fn searches(&self) -> Vec<SearchEntry> {
        self.data.lock().unwrap().searches.clone()
    }

    pub fn remove_search(&self, e: &SearchEntry) {
        let key = e.key();
        let mut d = self.data.lock().unwrap();
        d.searches.retain(|x| x.key() != key);
        self.save(&d);
    }

    pub fn clear_searches(&self) {
        let mut d = self.data.lock().unwrap();
        d.searches.clear();
        self.save(&d);
    }

    /// A song started playing.
    pub fn played(&self, item: &QItem) {
        let mut d = self.data.lock().unwrap();
        let plays = match d.played.iter().position(|p| p.item.id == item.id) {
            Some(i) => d.played.remove(i).plays,
            None => 0,
        };
        d.played.insert(0, Played { item: item.clone(), plays: plays.saturating_add(1), last: now() });
        self.save(&d);
    }

    pub fn recent(&self) -> Vec<Played> {
        self.data.lock().unwrap().played.clone()
    }

    pub fn forget_played(&self, id: Option<&str>) {
        let mut d = self.data.lock().unwrap();
        match id {
            Some(id) => d.played.retain(|p| p.item.id != id),
            None => d.played.clear(),
        }
        self.save(&d);
    }

    /// What you play, for ranking search results.
    pub fn taste(&self) -> Taste {
        let d = self.data.lock().unwrap();
        let mut t = Taste::default();
        for p in &d.played {
            *t.songs.entry(p.item.id.clone()).or_default() += p.plays;
            *t.artists.entry(search::squash(&p.item.artist)).or_default() += p.plays;
        }
        // picking something from search results counts too, a little
        for e in d.searches.iter().take(200) {
            if let Some(a) = &e.artist {
                *t.artists.entry(search::squash(&a.name)).or_default() += 1;
            }
            if let Some(tr) = &e.track {
                *t.songs.entry(tr.id.clone()).or_default() += 1;
            }
        }
        t
    }

    /// The artists you've played most, by name.
    pub fn top_artists(&self, n: usize) -> Vec<String> {
        let d = self.data.lock().unwrap();
        let mut by: HashMap<String, (String, u32)> = HashMap::new();
        for p in &d.played {
            let name = sono_core::catalog::primary_artist(&p.item.artist);
            let key = search::squash(&name);
            if key.is_empty() || key.starts_with("unknown") {
                continue;
            }
            by.entry(key).or_insert((name, 0)).1 += p.plays.max(1);
        }
        let mut all: Vec<(String, u32)> = by.into_values().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        all.into_iter().take(n).map(|(name, _)| name).collect()
    }

    /// The artists you've played most, each with the song of theirs you've played most.
    pub fn favourites(&self, n: usize) -> Vec<sono_core::home::Seed> {
        let who = |p: &Played| search::squash(&sono_core::catalog::primary_artist(&p.item.artist));
        let names = self.top_artists(n);
        let d = self.data.lock().unwrap();
        let most = |key: String| d.played.iter().filter(|p| who(p) == key).max_by_key(|p| (p.plays, p.last)).map(|p| p.item.title.clone());
        names.into_iter().map(|artist| sono_core::home::Seed { song: most(search::squash(&artist)), artist }).collect()
    }

    /// Online songs you've played, as search candidates. Offline, only those still in the
    /// cache (they're the ones that can play).
    pub fn played_web(&self, offline: bool) -> Vec<WebTrack> {
        let d = self.data.lock().unwrap();
        d.played.iter().filter(|p| p.item.url.is_some() && (!offline || p.item.path.exists())).map(|p| as_web(&p.item)).collect()
    }

    /// What can move to another device: recent searches, and the online songs you've
    /// played (your own files stay on this computer).
    pub fn export(&self) -> serde_json::Value {
        let d = self.data.lock().unwrap();
        let played: Vec<&Played> = d.played.iter().filter(|p| p.item.url.is_some()).collect();
        serde_json::json!({ "searches": d.searches, "played": played })
    }

    /// Bring in another device's history: anything new is added, and songs played on both
    /// add up their plays. Returns how many searches and songs were new.
    pub fn merge(&self, v: &serde_json::Value) -> (usize, usize) {
        let other: Data = serde_json::from_value(v.clone()).unwrap_or_default();
        let mut d = self.data.lock().unwrap();
        let mut new_searches = 0;
        for e in other.searches {
            if !d.searches.iter().any(|x| x.key() == e.key()) {
                d.searches.push(e);
                new_searches += 1;
            }
        }
        d.searches.sort_by_key(|e| std::cmp::Reverse(e.at));
        let mut new_played = 0;
        for p in other.played {
            match d.played.iter_mut().find(|x| x.item.id == p.item.id) {
                Some(x) => {
                    x.plays = x.plays.saturating_add(p.plays);
                    x.last = x.last.max(p.last);
                }
                None => {
                    // it plays from this computer's cache, not the other one's
                    let mut p = p;
                    if let Some(name) = p.item.path.file_name().map(|n| n.to_os_string()) {
                        p.item.path = std::path::PathBuf::from(name);
                    }
                    d.played.push(p);
                    new_played += 1;
                }
            }
        }
        d.played.sort_by_key(|p| std::cmp::Reverse(p.last));
        self.save(&d);
        (new_searches, new_played)
    }

    /// Cover art of an online song you've played.
    pub fn art_of(&self, id: &str) -> Option<String> {
        self.data.lock().unwrap().played.iter().find(|p| p.item.id == id).and_then(|p| p.item.art.clone())
    }
}

/// An online song from the queue, back as a library song (to show and play it again).
pub fn as_web(q: &QItem) -> WebTrack {
    WebTrack {
        id: q.id.clone(),
        source: q.id.split(':').next().unwrap_or("web").to_string(),
        title: q.title.clone(),
        artist: q.artist.clone(),
        album: q.album.clone(),
        duration: q.duration,
        art: q.art.clone(),
        stream: q.url.clone().unwrap_or_default(),
        preview: q.id.starts_with("itunes:") || q.url.as_deref().is_some_and(|u| u.starts_with(sono_core::catalog::PREVIEW_PREFIX)),
        canonical: ["deezer:", "itunes:", "musicbrainz:", "discogs:"].iter().any(|p| q.id.starts_with(p)),
        ..Default::default()
    }
}

/// Called by the player whenever a song starts.
pub fn record_play(app: &AppHandle, item: &QItem) {
    if let Some(h) = app.try_state::<History>() {
        h.played(item);
        let _ = app.emit("sono://played", ());
    }
}

// ---------------------------------------------------------------- commands

#[tauri::command]
pub fn search_history(h: State<'_, History>) -> Vec<SearchEntry> {
    h.searches()
}

#[tauri::command]
pub fn search_history_add(h: State<'_, History>, entry: SearchEntry) -> Vec<SearchEntry> {
    h.add_search(entry);
    h.searches()
}

#[tauri::command]
pub fn search_history_remove(h: State<'_, History>, entry: SearchEntry) -> Vec<SearchEntry> {
    h.remove_search(&entry);
    h.searches()
}

#[tauri::command]
pub fn search_history_clear(h: State<'_, History>) -> Vec<SearchEntry> {
    h.clear_searches();
    Vec::new()
}

#[tauri::command]
pub fn recent_get(h: State<'_, History>) -> Vec<Played> {
    h.recent()
}

/// Forget one song you played (`id`), or all of them.
#[tauri::command]
pub fn recent_forget(h: State<'_, History>, id: Option<String>) -> Vec<Played> {
    h.forget_played(id.as_deref());
    h.recent()
}

/// Play from the recently played list. Songs whose files are gone, and online songs that
/// aren't cached while there's no internet, are skipped when their turn comes.
#[tauri::command]
pub async fn recent_play(app: AppHandle, ids: Vec<String>, start: usize) -> Res<crate::state::Status> {
    let items: Vec<QItem> = {
        let h = app.state::<History>();
        let all = h.recent();
        ids.iter().filter_map(|id| all.iter().find(|p| &p.item.id == id).map(|p| p.item.clone())).collect()
    };
    if items.is_empty() {
        return Err(fail("nothing to play"));
    }
    let start = start.min(items.len() - 1);
    crate::commands::replace_queue(app, items, start, false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sono-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn q(id: &str, artist: &str) -> QItem {
        QItem {
            id: id.into(),
            path: PathBuf::from("/nope"),
            title: "Song".into(),
            artist: artist.into(),
            album: String::new(),
            album_id: String::new(),
            duration: 100.0,
            url: Some("https://x/s.mp3".into()),
            art: None,
            song: None,
        }
    }

    #[test]
    fn searches_are_kept_newest_first_once_each() {
        let d = tmp("s");
        let h = History::new(&d);
        h.add_search(SearchEntry { kind: "query".into(), text: "Radiohead".into(), ..Default::default() });
        h.add_search(SearchEntry { kind: "query".into(), text: "kito".into(), ..Default::default() });
        h.add_search(SearchEntry { kind: "query".into(), text: "radiohead ".into(), ..Default::default() });
        h.add_search(SearchEntry { kind: "query".into(), text: "r".into(), ..Default::default() });
        let texts: Vec<String> = h.searches().into_iter().map(|e| e.text).collect();
        assert_eq!(texts, ["radiohead ", "kito"]);
        // and they survive a restart
        let h2 = History::new(&d);
        assert_eq!(h2.searches().len(), 2);
        h2.remove_search(&SearchEntry { kind: "query".into(), text: "KITO".into(), ..Default::default() });
        assert_eq!(h2.searches().len(), 1);
        h2.clear_searches();
        assert!(History::new(&d).searches().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plays_are_counted_and_teach_taste() {
        let d = tmp("p");
        let h = History::new(&d);
        h.played(&q("audius:1", "Kito"));
        h.played(&q("audius:2", "Other"));
        h.played(&q("audius:1", "Kito"));
        let r = h.recent();
        assert_eq!(r.iter().map(|p| (p.item.id.as_str(), p.plays)).collect::<Vec<_>>(), [("audius:1", 2), ("audius:2", 1)]);
        let t = h.taste();
        assert_eq!(t.artists.get("kito"), Some(&2));
        assert_eq!(h.played_web(false).len(), 2);
        assert!(h.played_web(true).is_empty(), "offline, only cached songs");
        assert_eq!(h.played_web(false)[0].source, "audius");
        h.forget_played(Some("audius:2"));
        assert_eq!(History::new(&d).recent().len(), 1);
        h.forget_played(None);
        assert!(History::new(&d).recent().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}

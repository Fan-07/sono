//! Keeps the music going: when the song playing is the last one queued, songs that go with it
//! are lined up after it, a few at a time. A playlist or an album plays as it is; this only
//! takes over where it ends (and not while something is on repeat).
//!
//! Also the "Something different" button, which leaves for another kind of music. What goes
//! with what is worked out in `sono_core::similar`; here it's turned into songs that can play.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sono_core::online::WebTrack;
use sono_core::similar::{self, Dice, song_key};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{Fail, blocking, fail};
use crate::state::{self, AppState, QItem, Queue, Repeat, Status};

type Res<T> = Result<T, Fail>;

/// Whether to keep playing at all (Settings).
static ON: AtomicBool = AtomicBool::new(true);

/// One look for songs at a time: a second one waits, and then usually finds nothing left to do.
static LOOKING: Mutex<()> = Mutex::new(());

/// The kinds of music "Something different" went to lately, so it doesn't go back there.
static VISITED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Songs lined up ahead, and how few may be left before more are looked for.
const AHEAD: usize = 5;
const FEW: usize = 3;
/// Songs from the history that aren't played again so soon.
const RECENT: usize = 40;
/// How many songs to try before giving up, when none of them can play.
const TRIES: usize = 12;
/// How long Next waits for a similar song before it goes back to the start instead.
const PATIENCE: Duration = Duration::from_secs(25);

fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

impl Queue {
    fn upcoming_ids(&self) -> impl Iterator<Item = &String> {
        self.order.iter().skip(self.at + 1).filter_map(|&i| self.items.get(i)).map(|i| &i.id)
    }

    /// Where in Up next the songs Sono chose begin.
    pub fn similar_from(&self) -> Option<usize> {
        self.upcoming_ids().position(|id| self.similar.contains(id))
    }

    /// Whether this queue has (almost) run out of what was picked for it.
    fn wants_more(&self, fewer_than: usize) -> bool {
        if self.repeat != Repeat::Off || !self.current().is_some_and(|i| !state::is_live(i)) {
            return false;
        }
        // (songs that can't play don't count: the music would stop there)
        let mut left = self.order.iter().skip(self.at + 1).filter_map(|&i| self.items.get(i)).filter(|i| !crate::web::cant_now(i)).take(fewer_than);
        let mut n = 0;
        left.all(|i| {
            n += 1;
            self.similar.contains(&i.id)
        }) && n < fewer_than
    }

    fn add_similar(&mut self, item: QItem) {
        self.similar.push(item.id.clone());
        self.order.push(self.items.len());
        self.items.push(item);
    }

    /// Take out one song Sono chose that hasn't played yet. False if you queued it yourself.
    pub fn drop_similar_one(&mut self, id: &str) -> bool {
        let pos = (self.at + 1..self.order.len()).find(|&p| self.items[self.order[p]].id == id);
        self.similar.iter().any(|s| s == id) && pos.is_some_and(|p| self.remove(p))
    }

    /// Take out the songs Sono chose that haven't played yet.
    pub fn drop_similar(&mut self) {
        for pos in (self.at + 1..self.order.len()).rev() {
            if self.similar.contains(&self.items[self.order[pos]].id) {
                self.remove(pos);
            }
        }
    }
}

/// Repeat was changed: what repeats is what was picked, without the songs Sono added.
pub fn repeat_changed(app: &AppHandle) {
    let looped = {
        let st = app.state::<AppState>();
        let mut q = st.queue.lock().unwrap();
        if q.repeat != Repeat::Off {
            q.drop_similar();
        }
        q.repeat != Repeat::Off
    };
    if !looped {
        top_up(app);
    }
}

/// Settings: keep playing similar songs, or stop where the queue ends.
#[tauri::command]
pub fn set_similar(app: AppHandle, st: State<'_, AppState>, on: bool) -> Status {
    ON.store(on, Ordering::Relaxed);
    if on {
        top_up(&app);
    } else {
        st.queue.lock().unwrap().drop_similar();
    }
    state::status(&st)
}

/// A song started: if it's the last one or nearly, line up more in the background.
pub fn top_up(app: &AppHandle) {
    let wants = |app: &AppHandle| on() && app.state::<AppState>().queue.lock().unwrap().wants_more(FEW);
    if !wants(app) {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("sono-similar".into()).spawn(move || {
        let _one = LOOKING.lock().unwrap_or_else(|e| e.into_inner());
        if wants(&app) {
            line_up(&app, AHEAD, false);
        }
    });
}

/// The queue ran out before anything was lined up (Next was quick, or the look-up slow): wait
/// for a similar song now, `here`: one that's on this device. Says whether there is one to go
/// on to.
pub fn wait_for_one(app: &AppHandle, ticket: u64, here: bool) -> bool {
    let st = app.state::<AppState>();
    let since = Instant::now();
    while on() && st.starts.is_current(ticket) && since.elapsed() < PATIENCE {
        {
            let q = st.queue.lock().unwrap();
            if q.next_that(|i| !crate::web::cant_now(i)).is_some() {
                return true;
            }
            if !q.wants_more(1) {
                return false;
            }
        }
        match LOOKING.try_lock() {
            Ok(_one) => return line_up(app, 1, here),
            Err(std::sync::TryLockError::Poisoned(_)) => return false,
            Err(std::sync::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

/// Whether similar songs carry on after this queue.
pub fn carries_on(q: &Queue) -> bool {
    on() && q.wants_more(1)
}

/// A song to play next: one of yours, or an online one that still has to be found in full.
enum Pick {
    Yours(sono_core::library::Track),
    Online(WebTrack),
}

impl Pick {
    fn name(&self) -> (String, String) {
        match self {
            Pick::Yours(t) => (t.title.clone(), t.artist.clone()),
            Pick::Online(t) => (t.title.clone(), t.artist.clone()),
        }
    }

    /// As something the player can play, if it can be.
    fn ready(self, app: &AppHandle) -> Option<QItem> {
        match self {
            Pick::Yours(t) => Some(crate::web::own_song(t)),
            Pick::Online(t) => crate::web::ready_to_play(app, &t),
        }
        .filter(|i| !crate::web::cant_now(i))
    }
}

/// Songs not to play again just yet: the queue's own, and those heard lately.
fn heard(app: &AppHandle, recent: usize) -> HashSet<String> {
    let st = app.state::<AppState>();
    let mut keys: HashSet<String> = st.queue.lock().unwrap().items.iter().map(|i| song_key(&i.title, &i.artist)).collect();
    if let Some(h) = app.try_state::<crate::history::History>() {
        keys.extend(h.recent().iter().take(recent).map(|p| song_key(&p.item.title, &p.item.artist)));
    }
    keys
}

/// Your own songs that go with this one (or don't). A small library may repeat itself sooner.
fn yours(app: &AppHandle, now: &QItem, alike: bool, dice: &mut Dice) -> Vec<Pick> {
    let tracks = app.state::<AppState>().library.lock().unwrap().tracks.clone();
    let heard = heard(app, RECENT.min(tracks.len() / 3));
    let found = similar::from_library(&tracks, &now.artist, &now.path, alike, dice);
    similar::arrange(found.into_iter().map(Pick::Yours).collect(), Pick::name, &heard, &now.artist)
}

/// Put songs like the one playing after it until `goal` are waiting, only from this device if
/// they have to be `here`. Says whether any were.
fn line_up(app: &AppHandle, goal: usize, here: bool) -> bool {
    let st = app.state::<AppState>();
    let Some(now) = st.queue.lock().unwrap().current().cloned() else { return false };
    let mut picks = Vec::new();
    if !here && crate::connection::is_online() {
        let found = similar::like(&now.title, &now.artist).unwrap_or_default();
        picks = similar::arrange(found.into_iter().map(Pick::Online).collect(), Pick::name, &heard(app, RECENT), &now.artist);
        picks.truncate(TRIES);
    }
    // offline, or online but nothing came of it: from your library
    let mut added = add(app, &now, picks, goal);
    if !added {
        added = add(app, &now, yours(app, &now, true, &mut Dice::from_clock()), goal);
    }
    added
}

fn add(app: &AppHandle, now: &QItem, picks: Vec<Pick>, goal: usize) -> bool {
    let st = app.state::<AppState>();
    let mut added = false;
    for pick in picks {
        // (looking a song up can take seconds: another may be playing by now, with its own
        // songs to follow)
        let wanted = |q: &Queue| on() && q.wants_more(goal) && q.current().is_some_and(|c| c.id == now.id);
        if !wanted(&st.queue.lock().unwrap()) {
            break;
        }
        let Some(item) = pick.ready(app) else { continue };
        {
            let mut q = st.queue.lock().unwrap();
            if !wanted(&q) {
                break;
            }
            if q.items.iter().any(|i| i.id == item.id) {
                continue;
            }
            q.add_similar(item);
        }
        let _ = app.emit("sono://status", state::status(&st));
        if !added {
            crate::web::prefetch_next(app);
        }
        added = true;
    }
    added
}

/// Leave for something entirely different: another kind of music, by someone else. What was
/// queued after this song makes way; Previous still goes back to it.
#[tauri::command]
pub async fn play_different(app: AppHandle) -> Res<Status> {
    let Some(now) = app.state::<AppState>().queue.lock().unwrap().current().cloned() else {
        return Err(fail("play something first, then Sono can find something different"));
    };
    let was_playing = app.state::<AppState>().engine_if_open().is_some_and(|e| e.is_playing());
    let ticket = state::hush(&app, |_| Vec::new());
    blocking(move || {
        let st = app.state::<AppState>();
        let Some((kind, item)) = different(&app, &now, ticket) else {
            state::unhush(&app, ticket);
            // the song you were on carries on, unless another was picked meanwhile
            let mine = st.starts.if_current(ticket, || {
                if let Some(e) = st.engine_if_open().filter(|_| was_playing) {
                    e.play();
                }
            });
            let s = state::status(&st);
            if mine.is_none() {
                return Ok(s);
            }
            let _ = app.emit("sono://status", s);
            let why = if crate::connection::is_online() { "couldn't find something different just now" } else { "nothing in your library is different enough from this song" };
            return Err(fail(why));
        };
        let at = st.starts.if_current(ticket, || {
            let mut q = st.queue.lock().unwrap();
            q.clear_upcoming();
            // the old songs coming round again wouldn't be different
            if q.repeat == Repeat::All {
                q.repeat = Repeat::Off;
            }
            q.add_similar(item);
            q.order.len() - 1
        });
        if let Some(at) = at {
            state::start(&app, at).map_err(fail)?;
            if let Some(kind) = kind {
                let _ = app.emit("sono://toast", format!("Something different: {kind}"));
            }
        }
        Ok(state::status(&st))
    })
    .await
}

/// A song that has nothing to do with `now`, and what kind of music it is when that's known.
fn different(app: &AppHandle, now: &QItem, ticket: u64) -> Option<(Option<&'static str>, QItem)> {
    let st = app.state::<AppState>();
    let mut dice = Dice::from_clock();
    if crate::connection::is_online() {
        let visited = VISITED.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Ok((kind, songs)) = similar::unlike(&now.title, &now.artist, &visited, &mut dice) {
            for t in similar::arrange(songs, |t| (t.title.clone(), t.artist.clone()), &heard(app, RECENT), &now.artist) {
                if !st.starts.is_current(ticket) {
                    return None;
                }
                if let Some(item) = crate::web::ready_to_play(app, &t) {
                    let mut v = VISITED.lock().unwrap_or_else(|e| e.into_inner());
                    v.push(kind);
                    if v.len() > 5 {
                        v.remove(0);
                    }
                    return Some((Some(kind), item));
                }
            }
        }
    }
    yours(app, now, false, &mut dice).into_iter().find_map(|p| p.ready(app)).map(|item| (None, item))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> QItem {
        let v = serde_json::json!({ "id": id, "path": format!("{id}.mp3"), "title": id, "artist": "", "album": "", "album_id": "", "duration": 1.0 });
        serde_json::from_value(v).unwrap()
    }

    fn queue(n: usize) -> Queue {
        let mut q = Queue::default();
        q.add((0..n).map(|i| item(&i.to_string())).collect(), false);
        q
    }

    fn ids(q: &Queue) -> Vec<&str> {
        q.order.iter().map(|&i| q.items[i].id.as_str()).collect()
    }

    #[test]
    fn a_playlist_plays_out_before_similar_songs_come() {
        let mut q = queue(4);
        assert!(!q.wants_more(FEW), "three of your own songs are waiting");
        q.at = 2;
        assert!(!q.wants_more(FEW), "one still is");
        q.at = 3;
        assert!(q.wants_more(FEW));
        q.repeat = Repeat::All;
        assert!(!q.wants_more(FEW), "it starts over instead");
        q.repeat = Repeat::One;
        assert!(!q.wants_more(FEW));
        assert!(!queue(0).wants_more(FEW));
    }

    #[test]
    fn more_come_before_the_similar_songs_run_out() {
        let mut q = queue(1);
        for i in 0..AHEAD {
            q.add_similar(item(&format!("s{i}")));
        }
        assert_eq!(q.similar_from(), Some(0));
        assert!(!q.wants_more(FEW));
        q.at = AHEAD - FEW + 1;
        assert!(q.wants_more(FEW));
        assert!(!q.wants_more(1));
    }

    #[test]
    fn an_album_that_cant_play_on_is_followed_by_similar_songs() {
        let mut q = Queue::default();
        q.add(["a0", "a1", "a2", "a3"].map(item).to_vec(), false);
        assert!(!q.wants_more(1), "the album goes first");
        for gone in ["a1.mp3", "a2.mp3"] {
            crate::web::note_cant(gone.as_ref(), true);
        }
        assert!(!q.wants_more(1), "one of it still plays");
        assert_eq!(q.next_that(|i| !crate::web::cant_now(i)).unwrap().id, "a3", "and it's fetched ahead");
        crate::web::note_cant("a3.mp3".as_ref(), true);
        assert!(carries_on(&q) && q.wants_more(FEW));
        q.add_similar(item("s0"));
        assert!(!q.wants_more(1), "there's one to go on to");
        q.repeat = Repeat::All;
        assert!(!q.wants_more(1), "it goes round instead");
        crate::web::note_cant("a3.mp3".as_ref(), false);
        assert_eq!(q.next_that(|i| !crate::web::cant_now(i)).unwrap().id, "a3", "it can play after all");
        crate::web::note_cant("a3.mp3".as_ref(), true);
        crate::web::note_cant("s0.mp3".as_ref(), true);
        q.at = 3;
        assert_eq!(q.next_that(|i| !crate::web::cant_now(i)).unwrap().id, "a0", "round to the start");
    }

    #[test]
    fn a_similar_song_that_cant_play_makes_way_but_yours_stay() {
        let mut q = queue(2);
        q.add_similar(item("s0"));
        assert!(!q.drop_similar_one("1"), "you queued it");
        assert!(q.drop_similar_one("s0") && !q.drop_similar_one("s0"));
        assert_eq!(ids(&q), ["0", "1"]);
    }

    #[test]
    fn songs_you_queue_come_before_the_ones_sono_chose() {
        let mut q = queue(1);
        q.add_similar(item("s0"));
        q.add_similar(item("s1"));
        q.add(vec![item("mine")], false);
        assert_eq!(ids(&q), ["0", "mine", "s0", "s1"]);
        assert_eq!(q.similar_from(), Some(1));
        assert!(!q.wants_more(FEW));
        q.add(vec![item("next")], true);
        assert_eq!(ids(&q), ["0", "next", "mine", "s0", "s1"]);
    }

    #[test]
    fn repeating_leaves_out_what_sono_added() {
        let mut q = queue(2);
        q.at = 1;
        q.add_similar(item("s0"));
        q.add_similar(item("s1"));
        q.at = 2; // on the first similar song: it stays, being the one playing
        q.drop_similar();
        assert_eq!(ids(&q), ["0", "1", "s0"]);
        assert_eq!(q.current().unwrap().id, "s0");
    }
}

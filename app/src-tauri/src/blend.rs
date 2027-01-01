//! Running one song into the next. Half a minute before a song ends, the next one is opened
//! and `sono_core::blend` works out how the two should meet; the engine then makes the switch
//! by itself at that exact moment, and this moves the queue along with it.
//!
//! Only for songs that run out on their own: picking a song still switches at once. Every
//! pick takes a newer ticket (`Starts`), and anything prepared here under an older one is
//! dropped.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use sono_core::engine::Engine;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{self, AppState, QItem, Queue, Repeat};

/// Seconds of listening left when the next song gets opened. Enough for a slow phone, short
/// enough that two whole songs aren't kept in memory for long.
const AHEAD: f64 = 30.0;

/// Whether songs blend at all (Settings).
static ON: AtomicBool = AtomicBool::new(true);

#[tauri::command]
pub fn set_blend(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Which song follows which. If any of it changes, what was prepared no longer fits.
#[derive(Clone, PartialEq, Debug)]
struct Pair {
    ticket: u64,
    at: usize,
    now: String,
    next_at: usize,
    next: String,
}

#[derive(Default)]
struct Blend {
    /// In the engine, waiting for its moment.
    armed: Option<Pair>,
    /// Opened (or being opened) already: not again, also if it couldn't be.
    tried: Option<Pair>,
    /// The engine's count of takeovers, as of the last look.
    seen: u64,
}

/// What follows what now, with the next song itself. None when nothing should blend.
fn pair(q: &Queue, ticket: u64) -> Option<(Pair, QItem, bool)> {
    // (a song on repeat just starts over)
    if q.repeat == Repeat::One {
        return None;
    }
    let now = q.current()?;
    let next_at = q.after_end()?;
    // (something long is never here whole, and blending takes two whole songs)
    let next = q.order.get(next_at).and_then(|&i| q.items.get(i)).filter(|i| !state::is_long(i))?;
    let album = !q.shuffle && next_at == q.at + 1 && !now.album.is_empty() && now.album_id == next.album_id;
    Some((Pair { ticket, at: q.at, now: now.id.clone(), next_at, next: next.id.clone() }, next.clone(), album))
}

/// Where the song that took over is in the queue now: the place it had, unless the queue was
/// changed in that very moment.
fn place(q: &Queue, p: &Pair) -> Option<usize> {
    let is = |at: usize| q.order.get(at).and_then(|&i| q.items.get(i)).is_some_and(|i| i.id == p.next);
    if is(p.next_at) { Some(p.next_at) } else { (0..q.order.len()).find(|&at| is(at)) }
}

/// The ticker's part in it: kept from one look to the next.
#[derive(Default)]
pub struct Blender {
    engine: Option<std::sync::Weak<Engine>>,
    state: Arc<Mutex<Blend>>,
}

impl Blender {
    /// Called by the player's ticker several times a second.
    pub fn tick(&mut self, app: &AppHandle, engine: &Arc<Engine>) {
        // a new engine (the sound moved to another device) knows nothing of the old one's
        if !self.engine.as_ref().is_some_and(|e| std::ptr::eq(e.as_ptr(), Arc::as_ptr(engine))) {
            self.engine = Some(Arc::downgrade(engine));
            self.state = Arc::default();
        }
        let st = app.state::<AppState>();
        let mut b = self.state.lock().unwrap();

        let blends = engine.blends();
        if blends != b.seen {
            b.seen = blends;
            if let Some(p) = b.armed.take() {
                took_over(app, &p);
            }
        }

        let wanted = if ON.load(Ordering::Relaxed) && !crate::sleep::ends_with_song() {
            pair(&st.queue.lock().unwrap(), st.starts.latest())
        } else {
            None
        };
        if b.armed.is_some() && b.armed.as_ref() != wanted.as_ref().map(|w| &w.0) {
            // the queue changed, or a picked song pushed it out of the engine. (If it took over
            // just now, it's still `armed` for the next look, which moves the queue)
            if engine.disarm() || engine.blends() == b.seen {
                b.armed = None;
                b.tried = None;
            }
            return;
        }
        let Some((p, next, album)) = wanted else { return };
        if b.armed.is_some() || b.tried.as_ref() == Some(&p) || !engine.is_playing() || !engine.has_whole_track() {
            return;
        }
        let left = (engine.duration() - engine.position()) / engine.speed();
        // (an online song has to be here already: `prefetch_next` sees to that)
        if left > AHEAD || !next.path.exists() {
            return;
        }
        b.tried = Some(p.clone());
        let (app, engine, state) = (app.clone(), engine.clone(), self.state.clone());
        let _ = std::thread::Builder::new().name("sono-blend".into()).spawn(move || {
            // (a song that won't open is skipped the usual way, once it's its turn)
            let Ok(prepared) = engine.prepare(&next.path) else { return };
            let Some(plan) = engine.plan_blend(&prepared, album) else { return };
            let st = app.state::<AppState>();
            // (locked first, as the ticker does)
            let mut b = state.lock().unwrap();
            if b.tried.as_ref() != Some(&p) {
                return;
            }
            st.starts.if_current(p.ticket, || {
                engine.arm(prepared, plan);
                b.armed = Some(p.clone());
            });
        });
    }
}

/// The next song is playing: move the queue on to it, like `state::start` does.
fn took_over(app: &AppHandle, p: &Pair) {
    let st = app.state::<AppState>();
    *st.loaded.lock().unwrap() = Some(p.next.clone());
    let item = st.starts.if_current(p.ticket, || {
        let mut q = st.queue.lock().unwrap();
        if let Some(at) = place(&q, p) {
            q.at = at;
        }
        q.current().cloned()
    });
    // (another song was picked meanwhile: that one's on its way)
    let Some(Some(item)) = item else { return };
    let _ = app.emit("sono://status", state::status(&st));
    let app = app.clone();
    std::thread::spawn(move || {
        crate::history::record_play(&app, &item);
        state::spawn_scan(&app, item.path);
        crate::web::prefetch_next(&app);
        crate::similar::top_up(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(albums: &[&str]) -> Queue {
        let items = albums
            .iter()
            .enumerate()
            .map(|(i, a)| QItem {
                id: i.to_string(),
                path: format!("{i}.mp3").into(),
                title: String::new(),
                artist: String::new(),
                album: a.to_string(),
                album_id: a.to_string(),
                duration: 60.0,
                url: None,
                art: None,
                song: None,
            })
            .collect();
        let mut q = Queue { items, ..Queue::default() };
        q.reorder();
        q
    }

    #[test]
    fn only_neighbours_on_an_album_stay_gapless() {
        let mut q = queue(&["a", "a", "b", ""]);
        let album = |q: &Queue| pair(q, 1).map(|p| p.2);
        assert_eq!(album(&q), Some(true));
        q.at = 1;
        assert_eq!(album(&q), Some(false));
        q.at = 0;
        q.shuffle = true;
        assert_eq!(album(&q), Some(false), "shuffled, they're just two songs");
        let q = queue(&["", ""]);
        assert_eq!(album(&q), Some(false), "no album isn't an album");
    }

    #[test]
    fn nothing_blends_at_the_end_or_on_repeat_one() {
        let mut q = queue(&["a", "b"]);
        q.repeat = Repeat::One;
        assert!(pair(&q, 1).is_none());
        q.repeat = Repeat::Off;
        q.at = 1;
        assert!(pair(&q, 1).is_none());
        q.repeat = Repeat::All;
        assert_eq!(pair(&q, 1).unwrap().0.next_at, 0);
    }

    #[test]
    fn a_changed_queue_or_a_pick_makes_another_pair() {
        let mut q = queue(&["a", "b", "c"]);
        let before = pair(&q, 1).unwrap().0;
        assert_eq!(pair(&q, 1).unwrap().0, before);
        assert_ne!(pair(&q, 2).unwrap().0, before, "a pick");
        assert!(q.remove(1));
        assert_ne!(pair(&q, 1).unwrap().0, before, "another song is next");
    }

    #[test]
    fn the_song_is_found_wherever_it_went() {
        let mut q = queue(&["a", "b", "c"]);
        let p = pair(&q, 1).unwrap().0;
        assert_eq!(place(&q, &p), Some(1));
        q.order = vec![0, 2, 1];
        assert_eq!(place(&q, &p), Some(2));
        q.remove(2);
        assert_eq!(place(&q, &p), None);
    }
}

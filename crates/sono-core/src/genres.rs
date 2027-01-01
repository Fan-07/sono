//! Songs for a word of somebody's taste. A genre isn't a word to look for in titles ("rnb" finds
//! songs called "RnB"): its songs come from playlists people who know the genre made. Deezer's
//! own editors cover most genres; for the rest (Nepali, Punjabi…) YouTube Music's playlists do.
//! An artist's name brings their songs and those of artists like them.

use crate::catalog::{artist_named, artist_top, deezer, primary_artist, tracks_of, version_tags};
use crate::online::WebTrack;
use crate::search::{Query, fold, same_song_key, so_far, squash};
use crate::similar::{Dice, festive};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A genre: other ways to write it, what Deezer is asked, the editors whose playlists are all
/// about it, and words that tell one of its playlists by its title.
struct Genre {
    names: &'static [&'static str],
    ask: &'static str,
    editors: &'static [&'static str],
    titles: &'static [&'static str],
}

const fn g(names: &'static [&'static str], ask: &'static str, editors: &'static [&'static str], titles: &'static [&'static str]) -> Genre {
    Genre { names, ask, editors, titles }
}

const GENRES: &[Genre] = &[
    g(&["pop"], "pop hits", &["pop"], &[]),
    g(&["rock"], "rock", &["rock"], &["rock"]),
    g(&["hiphop", "rap", "hiphoprap"], "rap", &["rap"], &["rap", "hip hop"]),
    g(&["rnb", "randb", "rb", "rhythmandblues"], "r&b", &["r and b"], &["r and b"]),
    g(&["electronic", "edm", "dance", "electro"], "dance", &["dance and edm", "electronic"], &[]),
    g(&["house"], "house", &[], &["house"]),
    g(&["techno"], "techno", &[], &["techno"]),
    g(&["dnb", "drumandbass", "drumnbass"], "drum and bass", &[], &["drum and bass", "drum n bass"]),
    g(&["indie", "indierock", "indiepop"], "indie", &[], &["indie"]),
    g(&["alternative", "altrock", "alternativerock"], "alternative", &["alternative"], &["alternative", "alt rock", "grunge"]),
    g(&["metal", "heavymetal"], "metal", &["metal"], &["metal"]),
    g(&["kpop"], "k-pop", &["k pop"], &["k pop"]),
    g(&["lofi", "lofihiphop", "lofibeats"], "lofi", &[], &["lofi", "lo fi"]),
    g(&["jazz"], "jazz", &["jazz"], &["jazz"]),
    g(&["soul", "funk", "neosoul"], "soul", &["soul and funk"], &["soul"]),
    g(&["blues"], "blues", &[], &["blues"]),
    g(&["classical", "classicalmusic"], "classical", &["classical"], &["classical"]),
    g(&["punk", "poppunk", "punkrock"], "punk", &[], &["punk"]),
    g(&["country"], "country", &["country"], &["country"]),
    g(&["folk"], "folk", &["folk"], &["folk"]),
    g(&["latin"], "latin", &["latin"], &["latin"]),
    g(&["reggaeton"], "reggaeton", &[], &["reggaeton"]),
    g(&["reggae"], "reggae", &["reggae"], &["reggae"]),
    g(&["ambient"], "ambient", &[], &["ambient"]),
    g(&["bollywood", "hindi"], "", &[], &[]),
    g(&["nepali"], "", &[], &[]),
    g(&["punjabi"], "", &[], &[]),
];

fn genre(word: &str) -> Option<&'static Genre> {
    let w = squash(word);
    GENRES.iter().find(|g| g.names.contains(&w.as_str()))
}

/// Whether this word of a taste is a kind of music, not an artist or a mood.
pub fn is_genre(word: &str) -> bool {
    genre(word).is_some()
}

/// Whether `words` come one after another in `text` (both `fold`ed).
fn says(text: &str, words: &str) -> bool {
    format!(" {text} ").contains(&format!(" {words} "))
}

/// The playlists about a genre among what Deezer found, by its own editors: their ids.
fn about(genre: &Genre, found: &Value) -> Vec<String> {
    let named = |p: &&Value| !genre.titles.iter().any(|t| says(&fold(p["title"].as_str().unwrap_or("")), t));
    let other = ["lofi", "lo fi", "christmas", "xmas", "remixed"];
    let mut lists: Vec<&Value> = found["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            let (title, by) = (fold(p["title"].as_str().unwrap_or("")), fold(p["user"]["name"].as_str().unwrap_or("")));
            let Some(desk) = by.contains("deezer").then(|| by.replace("deezer", " ")).filter(|b| says(b, "editor")) else { return false };
            let desk = desk.split_whitespace().collect::<Vec<_>>().join(" ");
            let fits = genre.editors.iter().any(|e| says(&desk, e)) || genre.titles.iter().any(|t| says(&title, t));
            // (one genre's songs in the style of another aren't it: "lofi r&b")
            fits && !other.iter().any(|o| says(&title, o) && !genre.titles.contains(o)) && !festive(&title)
        })
        .collect();
    // the ones that say the genre first: an editor's others wander
    lists.sort_by_key(named);
    lists.into_iter().filter_map(|p| p["id"].as_u64().map(|i| i.to_string())).collect()
}

/// Songs for one word of a taste, different ones each time. Empty when nothing's known for it.
pub fn songs(word: &str, want: usize) -> Result<Vec<WebTrack>, String> {
    let mut dice = Dice::from_clock();
    let Some(g) = genre(word) else {
        let mine = of_artist(word, &mut dice);
        return if mine.len() >= 5 { Ok(mine.into_iter().take(want).collect()) } else { from_playlists(word, word, want, &mut dice) };
    };
    if !g.ask.is_empty()
        && let Ok(found) = deezer(&format!("/search/playlist?q={}&limit=50", crate::online::enc(g.ask)))
    {
        // the first few are the best known; not always the same ones
        let mut lists = about(g, &found);
        lists.truncate(6);
        dice.shuffle(&mut lists);
        let picked: Vec<Vec<WebTrack>> = lists.iter().take(3).filter_map(|id| deezer(&format!("/playlist/{id}/tracks?limit=100")).ok()).map(|v| tracks_of(&v)).collect();
        let songs = mixed(picked, "", 2, want, &mut dice);
        if songs.len() >= 8 {
            return Ok(songs);
        }
    }
    from_playlists(word, &format!("{word} songs"), want, &mut dice)
}

/// A genre's songs, kept to tell what's in it: a search you're still typing puts them first.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shelf {
    /// Most played first.
    pub songs: Vec<WebTrack>,
    keys: HashSet<String>,
    /// Artists (`squash`ed) with two songs here or more (one can be a guest or a mistake), and
    /// ones like the most listed of them: the playlists leave out some of the biggest.
    artists: HashSet<String>,
}

impl Shelf {
    pub fn new(mut songs: Vec<WebTrack>) -> Shelf {
        let mut keys = HashSet::new();
        songs.retain(|t| keys.insert(same_song_key(&t.title, &t.artist)));
        songs.sort_by_key(|t| std::cmp::Reverse(t.plays.unwrap_or(0)));
        let mut once = HashSet::new();
        let artists = songs.iter().map(|t| squash(&primary_artist(&t.artist))).filter(|a| !once.insert(a.clone())).collect();
        Shelf { songs, keys, artists }
    }

    /// Add the artists Deezer finds like two of the 15 with the most songs here.
    fn add_like(&mut self) {
        let mut by: HashMap<String, usize> = HashMap::new();
        for t in &self.songs {
            *by.entry(primary_artist(&t.artist)).or_default() += 1;
        }
        let mut most: Vec<(String, usize)> = by.into_iter().collect();
        most.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut once = HashSet::new();
        for (name, _) in most.iter().take(15) {
            let Some(id) = artist_named(name).and_then(|a| a.id?.strip_prefix("deezer:").map(str::to_string)) else { continue };
            let Ok(like) = deezer(&format!("/artist/{id}/related?limit=50")) else { continue };
            for a in like["data"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()) {
                if !once.insert(squash(a)) {
                    self.artists.insert(squash(a));
                }
            }
        }
    }

    /// Whether this song, or its artist, belongs to the genre.
    pub fn has(&self, t: &WebTrack) -> bool {
        self.keys.contains(&same_song_key(&t.title, &t.artist)) || self.has_artist(&t.artist)
    }

    pub fn has_artist(&self, artist: &str) -> bool {
        self.artists.contains(&squash(&primary_artist(artist)))
    }
}

/// One name for a genre however it's written, or nothing when the word isn't a genre.
pub fn known_as(word: &str) -> Option<&'static str> {
    genre(word).map(|g| g.names[0])
}

/// Everything in the playlists about a genre: a thousand songs or so. Asks about 40 things one
/// after another, so a search meanwhile isn't held up.
pub fn everything(word: &str) -> Result<Shelf, String> {
    let g = genre(word).ok_or("not a genre")?;
    let mut lists: Vec<String> = Vec::new();
    if !g.ask.is_empty() {
        for more in ["", " essentials", " hits"] {
            let found = deezer(&format!("/search/playlist?q={}&limit=100", crate::online::enc(&format!("{}{more}", g.ask))))?;
            for id in about(g, &found) {
                if !lists.contains(&id) {
                    lists.push(id);
                }
            }
        }
    }
    lists.truncate(20);
    let mut songs: Vec<WebTrack> = lists.iter().filter_map(|id| deezer(&format!("/playlist/{id}/tracks?limit=200")).ok()).flat_map(|v| tracks_of(&v)).collect();
    if songs.len() < 100 {
        for l in user_lists(word, &format!("{word} songs"))?.iter().take(6) {
            songs.extend(crate::ytm::browse_playlist(&l.id).map(|(_, _, t)| t).unwrap_or_default());
        }
    }
    songs.retain(|t| t.duration < 720.0 && !festive(&t.title));
    if songs.len() < 30 {
        return Err("too few songs".into());
    }
    let mut shelf = Shelf::new(songs);
    shelf.add_like();
    Ok(shelf)
}

/// The best-known songs on these shelves that what's typed so far could become.
pub fn starting(shelves: &[Arc<Shelf>], q: &Query, want: usize) -> Vec<WebTrack> {
    let mut found: Vec<&WebTrack> =
        shelves.iter().flat_map(|s| s.songs.iter().filter(|t| so_far(q, t).is_some() && version_tags(&t.title).is_empty()).take(want)).collect();
    found.sort_by_key(|t| std::cmp::Reverse(t.plays.unwrap_or(0)));
    let mut seen = HashSet::new();
    found.into_iter().filter(|t| seen.insert(same_song_key(&t.title, &t.artist))).take(want).cloned().collect()
}

/// What `input` could become, from the genres somebody picked: a few songs and artists.
pub fn suggestions(shelves: &[Arc<Shelf>], input: &str) -> Vec<String> {
    let q = Query::new(input);
    let mut out: Vec<String> = Vec::new();
    for t in starting(shelves, &q, 12) {
        let (title, artist) = (crate::online::norm(&t.title), primary_artist(&t.artist).to_lowercase());
        let s = if fold(&title).starts_with(&q.folded) { format!("{title} {artist}") } else { artist };
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out.truncate(3);
    out
}

/// An artist's best-known songs, and ones by artists like them.
fn of_artist(name: &str, dice: &mut Dice) -> Vec<WebTrack> {
    let Some(a) = artist_named(name).filter(|a| a.followers.unwrap_or(0) >= 1000) else { return Vec::new() };
    let Some(id) = a.id.as_deref().and_then(|i| i.strip_prefix("deezer:")) else { return Vec::new() };
    let top = artist_top(id, 25).unwrap_or_default();
    let like = deezer(&format!("/artist/{id}/radio?limit=40")).map(|v| tracks_of(&v)).unwrap_or_default();
    mixed(vec![top, like], "", 12, 40, dice)
}

/// The playlists YouTube Music finds for these words that say them in their title.
fn user_lists(word: &str, ask: &str) -> Result<Vec<crate::ytm::PlaylistHit>, String> {
    let w = fold(word);
    let mut lists = crate::ytm::search_playlists(ask, 12)?;
    lists.retain(|l| {
        let t = fold(&l.title);
        w.split(' ').any(|x| says(&t, x)) && !festive(&t) && (w.contains("lofi") || !says(&t, "lofi"))
    });
    Ok(lists)
}

/// Songs from the playlists YouTube Music finds for these words. Two are mixed, since anybody
/// can make one.
fn from_playlists(word: &str, ask: &str, want: usize, dice: &mut Dice) -> Result<Vec<WebTrack>, String> {
    let mut lists = user_lists(word, ask)?;
    lists.truncate(4);
    dice.shuffle(&mut lists);
    let picked = lists.iter().take(2).filter_map(|l| crate::ytm::browse_playlist(&l.id).ok()).map(|(_, _, t)| t).collect();
    // (uploads named after the genre are the ones this is meant to avoid)
    Ok(mixed(picked, word, 2, want, dice))
}

/// Shuffle each list, then take from them in turn. Out go repeats, whole albums in one video,
/// Christmas songs, more than `most` by one artist, and titles with `not` in them.
fn mixed(lists: Vec<Vec<WebTrack>>, not: &str, most: usize, want: usize, dice: &mut Dice) -> Vec<WebTrack> {
    let w = fold(not);
    let mut seen = HashSet::new();
    let mut by: std::collections::HashMap<String, usize> = Default::default();
    let lists = lists
        .into_iter()
        .map(|mut l| {
            dice.shuffle(&mut l);
            l
        })
        .collect();
    crate::online::interleave(lists)
        .into_iter()
        .filter(|t| t.duration < 720.0 && !festive(&t.title) && !says(&fold(&t.title), "vlog") && (w.is_empty() || !says(&fold(&t.title), &w)))
        .filter(|t| seen.insert(same_song_key(&t.title, &t.artist)))
        .filter(|t| {
            let n = by.entry(squash(&crate::catalog::primary_artist(&t.artist))).or_default();
            *n += 1;
            *n <= most
        })
        .take(want)
        .collect()
}

/// What goes between somebody's genres, so "For you" isn't only those: songs like the artists
/// they play most, or what's popular when they haven't played much.
pub fn besides(artists: &[String], want: usize) -> Vec<WebTrack> {
    let mut dice = Dice::from_clock();
    let mut names = artists.to_vec();
    dice.shuffle(&mut names);
    let mut lists: Vec<Vec<WebTrack>> = names.iter().take(2).map(|a| of_artist(a, &mut dice)).filter(|l| !l.is_empty()).collect();
    if lists.is_empty() {
        lists.extend(deezer("/chart/0/tracks?limit=50").map(|v| tracks_of(&v)));
    }
    mixed(lists, "", 4, want, &mut dice)
}

/// `extra` worked into `songs`: one after every three.
pub fn work_in(songs: Vec<WebTrack>, extra: Vec<WebTrack>) -> Vec<WebTrack> {
    let mut extra = extra.into_iter().filter(|e| !songs.iter().any(|t| t.id == e.id)).collect::<Vec<_>>().into_iter();
    let mut out = Vec::with_capacity(songs.len() * 4 / 3 + 1);
    for (i, t) in songs.into_iter().enumerate() {
        out.push(t);
        if i % 3 == 2 {
            out.extend(extra.next());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(id: &str, title: &str, artist: &str, duration: f64) -> WebTrack {
        WebTrack { id: id.into(), title: title.into(), artist: artist.into(), duration, ..Default::default() }
    }

    #[test]
    fn knows_every_way_to_write_a_genre() {
        for w in ["r&b", "RnB", "R & B", "Hip-Hop", "hip hop", "Lo-Fi", "k-pop", "Nepali", "drum & bass"] {
            assert!(is_genre(w), "{w}");
        }
        for w in ["Bonobo", "rainy day", "", "90s hits"] {
            assert!(!is_genre(w), "{w}");
        }
    }

    #[test]
    fn every_genre_on_the_welcome_screen_is_known() {
        let ts = include_str!("../../../app/src/lib/genres.ts");
        let pairs = ts.split("GENRES: Genre[] = [").nth(1).unwrap().split("].map(").next().unwrap();
        let words: Vec<&str> = pairs.split("\", \"").skip(1).filter_map(|x| x.split('"').next()).collect();
        assert!(words.len() > 15);
        for w in words {
            assert!(is_genre(w), "{w}");
        }
    }

    #[test]
    fn picks_playlists_about_the_genre() {
        let list = |id: u64, title: &str, by: &str| json!({ "id": id, "title": title, "user": { "name": by } });
        let found = json!({ "data": [
            list(1, "2000s R&B", "Ayoub - Deezer R&B Editor"),
            list(2, "lofi r&b", "Ayoub - Deezer R&B Editor"),
            list(3, "Christmas R&B", "Ayoub - Deezer R&B Editor"),
            list(4, "my rnb", "someone"),
            list(5, "Slow Jams", "Ayoub - Deezer R&B Editor"),
            list(6, "Rock Essentials", "Rod - Deezer Rock Editor"),
        ] });
        assert_eq!(about(genre("rnb").unwrap(), &found), ["1", "5"]);
    }

    #[test]
    fn a_genre_isnt_a_word_in_the_title() {
        let songs = mixed(
            vec![vec![
                song("1", "RnB Vibes", "A", 200.0),
                song("2", "Let Me Love You", "Mario", 200.0),
                song("3", "R&B mix 2026", "B", 3600.0),
                song("4", "Just a Friend", "Mario", 200.0),
                song("5", "How Do I Breathe", "Mario", 200.0),
                song("6", "Santa Tell Me", "C", 200.0),
            ]],
            "rnb",
            2,
            20,
            &mut Dice::new(7),
        );
        assert_eq!(songs.len(), 2, "two by one artist at most: {songs:?}");
        assert!(songs.iter().all(|t| t.artist == "Mario"));
    }

    #[test]
    fn suggests_songs_from_the_picked_genres() {
        let t = |id: &str, title: &str, artist: &str, plays: u64| WebTrack { plays: Some(plays), ..song(id, title, artist, 200.0) };
        let shelf = Arc::new(Shelf::new(vec![
            t("1", "One Step Closer", "Linkin Park", 800),
            t("2", "One Last Breath", "Creed", 700),
            t("3", "One Last Breath (Live)", "Creed", 900),
            t("4", "In the End", "Linkin Park", 950),
        ]));
        assert_eq!(suggestions(std::slice::from_ref(&shelf), "one l"), ["one last breath creed"]);
        assert_eq!(suggestions(std::slice::from_ref(&shelf), "one"), ["one step closer linkin park", "one last breath creed"]);
        assert_eq!(suggestions(std::slice::from_ref(&shelf), "linkin p"), ["linkin park"]);
        assert!(suggestions(std::slice::from_ref(&shelf), "o").is_empty(), "one letter says too little");
        // another song by an artist of the genre is the genre's too
        assert!(shelf.has(&t("9", "Numb", "Linkin Park", 1)) && !shelf.has(&t("9", "Higher", "Someone", 1)));
    }

    #[test]
    fn something_else_goes_in_between() {
        let many = |p: &str, n: usize| (0..n).map(|i| song(&format!("{p}{i}"), "x", "y", 1.0)).collect::<Vec<_>>();
        let ids: Vec<String> = work_in(many("g", 7), many("e", 9)).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["g0", "g1", "g2", "e0", "g3", "g4", "g5", "e1", "g6"]);
    }
}

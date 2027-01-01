//! What to play next when nothing else is queued: songs that go with the one playing, or,
//! when asked, something from another world altogether.
//!
//! Online, Deezer knows which artists go together: every artist there has a mix of their own
//! songs and their neighbours' (`like`). For something different, the song's genres are looked
//! up and a well-known artist of an unrelated kind of music is picked (`unlike`).
//!
//! Offline there's only your library, so songs are compared by who made them and by the genre
//! written in their files (`kinship`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::Value;

use crate::catalog::{artist_named, artist_set, artist_top, deezer, primary_artist, recording_key, tracks_of, version_tags};
use crate::library::Track;
use crate::online::{WebTrack, enc};
use crate::search::{fold, squash};

/// A kind of music: what it's called, Deezer's genres that belong to it, words a file's genre
/// may use for it, and well-known artists to start from (with their Deezer ids).
pub struct Family {
    pub name: &'static str,
    genres: &'static [u64],
    pub(crate) words: &'static [&'static str],
    pub(crate) artists: &'static [(&'static str, u64)],
}

/// Neighbours share genres on purpose: a rock song shouldn't lead to indie rock when something
/// different was asked for.
pub const FAMILIES: &[Family] = &[
    Family {
        name: "rock",
        genres: &[152, 155, 464, 85],
        words: &["rock", "metal", "punk", "grunge", "alternative", "hardcore", "emo"],
        artists: &[("Metallica", 119), ("Linkin Park", 92), ("Nirvana", 415), ("System of a Down", 458), ("AC/DC", 115), ("Red Hot Chili Peppers", 182)],
    },
    Family {
        name: "indie",
        genres: &[85, 152, 466],
        words: &["indie", "alternative", "rock", "shoegaze"],
        artists: &[("Arctic Monkeys", 1182), ("Tame Impala", 134790), ("The Strokes", 569), ("Bon Iver", 78668), ("Radiohead", 399), ("Cage The Elephant", 214810)],
    },
    Family {
        name: "pop",
        genres: &[132],
        words: &["pop"],
        artists: &[("Dua Lipa", 8706544), ("Adele", 75798), ("Bruno Mars", 429675), ("Taylor Swift", 12246), ("Coldplay", 892), ("Harry Styles", 5313805)],
    },
    Family {
        name: "hip hop",
        genres: &[116, 165],
        words: &["hip hop", "rap", "trap", "drill", "grime", "r and b", "rnb"],
        artists: &[("Kendrick Lamar", 525046), ("Eminem", 13), ("Travis Scott", 4495513), ("Nas", 73), ("OutKast", 9), ("J. Cole", 339209)],
    },
    Family {
        name: "R&B",
        genres: &[165, 116, 169],
        words: &["r and b", "rnb", "soul", "hip hop"],
        artists: &[("The Weeknd", 4050205), ("SZA", 5531258), ("Frank Ocean", 1350335), ("Usher", 17), ("Daniel Caesar", 5245183)],
    },
    Family {
        name: "soul and funk",
        genres: &[169, 165, 153],
        words: &["soul", "funk", "motown", "disco", "r and b"],
        artists: &[("Marvin Gaye", 1154), ("Stevie Wonder", 166), ("Earth, Wind & Fire", 248), ("Bill Withers", 1118), ("Aretha Franklin", 2059)],
    },
    Family {
        name: "electronic",
        genres: &[106, 113],
        words: &["electro", "electronic", "edm", "house", "techno", "trance", "dance", "dubstep", "drum and bass"],
        artists: &[("Daft Punk", 27), ("Avicii", 293585), ("Calvin Harris", 12178), ("Fred again..", 76053262), ("deadmau5", 142381), ("Justice", 6404)],
    },
    Family {
        name: "chill",
        genres: &[106],
        words: &["ambient", "lofi", "lo fi", "chillout", "downtempo", "chill"],
        artists: &[("Nujabes", 1978), ("Tycho", 63750), ("Bonobo", 2108), ("Brian Eno", 2042), ("Khruangbin", 5328540)],
    },
    Family {
        name: "jazz",
        genres: &[129, 153],
        words: &["jazz", "swing", "bebop", "big band", "blues"],
        artists: &[("Miles Davis", 1910), ("Louis Armstrong", 2337), ("Chet Baker", 5853), ("Dave Brubeck", 4080), ("Ella Fitzgerald", 3280)],
    },
    Family {
        name: "blues",
        genres: &[153, 129, 169],
        words: &["blues", "jazz", "soul"],
        artists: &[("B.B. King", 3614), ("Muddy Waters", 5414), ("John Lee Hooker", 1159), ("Etta James", 620), ("Stevie Ray Vaughan", 12297)],
    },
    Family {
        name: "reggae",
        genres: &[144],
        words: &["reggae", "dub", "ska", "dancehall"],
        artists: &[("Bob Marley & The Wailers", 719), ("Damian Marley", 254), ("Toots & The Maytals", 5871), ("Jimmy Cliff", 2425), ("Peter Tosh", 2326)],
    },
    Family {
        name: "country",
        genres: &[84, 466],
        words: &["country", "americana", "bluegrass", "folk"],
        artists: &[("Johnny Cash", 405), ("Chris Stapleton", 343290), ("Zach Bryan", 71855892), ("Dolly Parton", 8741), ("Luke Combs", 9626504)],
    },
    Family {
        name: "folk",
        genres: &[466, 84, 85],
        words: &["folk", "singer songwriter", "acoustic", "country", "americana"],
        artists: &[("Simon & Garfunkel", 2707), ("Mumford & Sons", 288092), ("The Lumineers", 793825), ("Bob Dylan", 808), ("Nick Drake", 2062)],
    },
    Family {
        name: "classical and piano",
        genres: &[98],
        words: &["classical", "piano", "orchestral", "opera", "baroque"],
        artists: &[("Ludovico Einaudi", 4331), ("Yiruma", 98985), ("Max Richter", 6690), ("Claude Debussy", 5176), ("Yann Tiersen", 762)],
    },
    Family {
        name: "film music",
        genres: &[173, 98],
        words: &["soundtrack", "score", "film", "ost", "orchestral"],
        artists: &[("Hans Zimmer", 1935), ("John Williams", 805), ("Ennio Morricone", 1536), ("Howard Shore", 556), ("Ramin Djawadi", 67835)],
    },
    Family {
        name: "Latin",
        genres: &[197, 122, 67, 65, 71, 75],
        words: &["latin", "reggaeton", "salsa", "bachata", "cumbia", "samba", "bossa nova", "brazilian", "mexicano"],
        artists: &[("Bad Bunny", 10583405), ("Shakira", 160), ("KAROL G", 5297021), ("Daddy Yankee", 3839)],
    },
    Family {
        name: "Afrobeats",
        genres: &[2],
        words: &["afrobeats", "afrobeat", "afropop", "amapiano", "african"],
        artists: &[("Burna Boy", 4338602), ("Wizkid", 3933641), ("Rema", 5259966), ("Tems", 13905711), ("Fela Kuti", 9440)],
    },
    Family {
        name: "Bollywood and Punjabi",
        genres: &[81],
        words: &["bollywood", "indian", "hindi", "punjabi", "filmi", "bhangra", "desi"],
        artists: &[("Arijit Singh", 3830821), ("A.R. Rahman", 491), ("Pritam", 290619), ("Shreya Ghoshal", 98371), ("Diljit Dosanjh", 1199677), ("AP Dhillon", 76708242)],
    },
    Family {
        name: "K-pop and J-pop",
        genres: &[16],
        words: &["k pop", "kpop", "j pop", "jpop", "anime", "korean", "japanese"],
        artists: &[("BTS", 6982223), ("BLACKPINK", 10803980), ("Stray Kids", 13923487), ("TWICE", 161553), ("NewJeans", 178008437), ("YOASOBI", 108153772), ("Ado", 121146382)],
    },
];

/// Dice, for picks that aren't the same every time.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed | 1)
    }

    pub fn from_clock() -> Dice {
        Dice::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64))
    }

    /// 0 up to (not including) `n`.
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n.max(1) as u64) as usize
    }

    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.roll(i + 1));
        }
    }
}

/// The same for every copy of a song, however its title is dressed up ("(Remastered)" and
/// such): how a song that was just heard is recognised.
pub fn song_key(title: &str, artist: &str) -> String {
    format!("{}|{}", recording_key(title), squash(&primary_artist(artist)))
}

// ---------------------------------------------------------------- online

/// The Deezer artist who made this song. Asked for with the song, since several artists can
/// share a name; by name alone when the catalog doesn't have the song.
fn artist_id(title: &str, artist: &str) -> Option<String> {
    let who = primary_artist(artist);
    if who.is_empty() || squash(&who).starts_with("unknown") {
        return None;
    }
    let plain = |s: &str| s.replace('"', " ");
    let q = format!("artist:\"{}\" track:\"{}\"", plain(&who), plain(&crate::online::norm(title)));
    let made_it = deezer(&format!("/search?q={}&limit=5", enc(&q))).ok().and_then(|v| credited(&v, artist));
    made_it.or_else(|| artist_named(&who)?.id?.strip_prefix("deezer:").map(str::to_string))
}

/// The id of the first of these songs' artists who is credited in `artist`.
fn credited(found: &Value, artist: &str) -> Option<String> {
    let names = artist_set(artist);
    let songs = found["data"].as_array()?;
    songs.iter().map(|t| &t["artist"]).find(|a| a["name"].as_str().is_some_and(|n| names.contains(&squash(n))))?["id"].as_u64().map(|id| id.to_string())
}

pub(crate) fn mix_of(id: &str) -> Result<Vec<WebTrack>, String> {
    Ok(tracks_of(&deezer(&format!("/artist/{id}/radio?limit=40"))?))
}

/// Songs that go with this one: its artist's, and those of artists like them. Never the same
/// list twice.
pub fn like(title: &str, artist: &str) -> Result<Vec<WebTrack>, String> {
    let id = artist_id(title, artist).ok_or("the catalog doesn't know this artist")?;
    mix_of(&id)
}

/// The genres of an artist's best-known albums.
fn genres_of(id: &str) -> HashSet<u64> {
    let Ok(top) = deezer(&format!("/artist/{id}/top?limit=5")) else { return HashSet::new() };
    let albums: HashSet<u64> = top["data"].as_array().into_iter().flatten().filter_map(|t| t["album"]["id"].as_u64()).collect();
    albums.into_iter().take(3).filter_map(|a| deezer(&format!("/album/{a}")).ok()).flat_map(|a| album_genres(&a)).collect()
}

fn album_genres(album: &Value) -> Vec<u64> {
    let all = album["genres"]["data"].as_array().into_iter().flatten().filter_map(|g| g["id"].as_u64());
    all.chain(album["genre_id"].as_u64()).filter(|g| *g > 0).collect()
}

/// The kinds of music that have nothing to do with a song: none of its genres, and none of the
/// artists that go with it (Deezer's genres have gaps, so both count). `visited`: the kinds
/// just been to, which are left out while there are others.
pub fn elsewhere(genres: &HashSet<u64>, neighbours: &HashSet<String>, visited: &[&str]) -> Vec<&'static Family> {
    let away: Vec<&Family> = FAMILIES
        .iter()
        .filter(|f| !f.genres.iter().any(|g| genres.contains(g)) && !f.artists.iter().any(|(a, _)| neighbours.contains(&squash(a))))
        .collect();
    let new: Vec<&Family> = away.iter().copied().filter(|f| !visited.contains(&f.name)).collect();
    if new.is_empty() { away } else { new }
}

/// Christmas songs: every December they fill the lists of artists who aren't about that at all.
pub(crate) fn festive(title: &str) -> bool {
    const WORDS: &[&str] = &["christmas", "xmas", "santa", "silent night", "winter wonderland", "jingle", "sleigh", "navidad", "with bells on", "drummer boy", "noel"];
    let t = format!(" {} ", fold(title));
    WORDS.iter().any(|w| t.contains(&format!(" {w} ")))
}

/// Well-known songs of a kind of music unrelated to this song, and what kind that is.
pub fn unlike(title: &str, artist: &str, visited: &[&str], dice: &mut Dice) -> Result<(&'static str, Vec<WebTrack>), String> {
    let (mut genres, mut neighbours) = (HashSet::new(), artist_set(artist).into_iter().collect::<HashSet<String>>());
    if let Some(id) = artist_id(title, artist) {
        genres = genres_of(&id);
        neighbours.extend(mix_of(&id).unwrap_or_default().iter().map(|t| squash(&primary_artist(&t.artist))));
    }
    let families = elsewhere(&genres, &neighbours, visited);
    if families.is_empty() {
        return Err("couldn't think of anything different".into());
    }
    let family = families[dice.roll(families.len())];
    let mut artists: Vec<u64> = family.artists.iter().map(|a| a.1).collect();
    dice.shuffle(&mut artists);
    let mut songs = Vec::new();
    let mut trouble = None;
    // two artists, in case nothing by the first can play
    for id in artists.into_iter().take(2) {
        match artist_top(&id.to_string(), 15) {
            Ok(mut top) => {
                top.retain(|t| !festive(&t.title));
                dice.shuffle(&mut top);
                top.truncate(6);
                songs.extend(top);
            }
            Err(e) => trouble = Some(e),
        }
    }
    match trouble {
        Some(e) if songs.is_empty() => Err(e),
        _ => Ok((family.name, songs)),
    }
}

/// Which of `songs` to play and in what order: nothing `heard` (by `song_key`), nothing twice,
/// no live takes or remixes, and not the same artist twice in a row where that can be helped.
/// `last`: who made the song before them.
pub fn arrange<T>(songs: Vec<T>, name: impl Fn(&T) -> (String, String), heard: &HashSet<String>, last: &str) -> Vec<T> {
    let mut seen = heard.clone();
    let mut left: Vec<(String, T)> = Vec::new();
    for s in songs {
        let (title, artist) = name(&s);
        if version_tags(&title).is_empty() && seen.insert(song_key(&title, &artist)) {
            left.push((squash(&primary_artist(&artist)), s));
        }
    }
    let mut last = squash(&primary_artist(last));
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let i = left.iter().position(|(a, _)| *a != last).unwrap_or(0);
        let (artist, s) = left.remove(i);
        last = artist;
        out.push(s);
    }
    out
}

// ---------------------------------------------------------------- your own songs

/// The parts of a genre as files write it: "Hard Rock; Metal" is two.
fn genre_parts(genre: &str) -> Vec<String> {
    genre.split([';', '/', ',', '|', '\0']).map(fold).filter(|g| !g.is_empty() && g != "other" && g != "unknown").collect()
}

fn families_of(parts: &[String]) -> Vec<&'static str> {
    let has = |part: &str, word: &str| format!(" {part} ").contains(&format!(" {word} "));
    FAMILIES.iter().filter(|f| f.words.iter().any(|w| parts.iter().any(|p| has(p, w)))).map(|f| f.name).collect()
}

/// How much two songs have in common, by artist and by genre (as their files give it).
/// 0: nothing that's known of.
pub fn kinship(a: (&str, &str), b: (&str, &str)) -> u32 {
    let theirs = artist_set(b.0);
    let same_artist = artist_set(a.0).iter().any(|n| !n.starts_with("unknown") && theirs.contains(n));
    let (ga, gb) = (genre_parts(a.1), genre_parts(b.1));
    let fb = families_of(&gb);
    let genre = if ga.iter().any(|g| gb.contains(g)) {
        3
    } else if families_of(&ga).iter().any(|f| fb.contains(f)) {
        2
    } else {
        0
    };
    genre + if same_artist { 3 } else { 0 }
}

/// Genres read from files so far: reading them takes a moment, and they rarely change.
static GENRES: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);

/// How many files at most to read genres from in one go (a phone manages about a hundred a
/// second).
const READ_AT_ONCE: usize = 400;

/// The genre written in a file, if one is.
pub fn genre_of(path: &std::path::Path) -> String {
    if let Some(g) = GENRES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(path)) {
        return g.clone();
    }
    let g = crate::library::genre(path).unwrap_or_default();
    GENRES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(path.to_path_buf(), g.clone());
    g
}

/// Songs of your own that go with this one (`alike`), or have nothing in common with it.
/// `path`: its file, when it's here, for its genre.
pub fn from_library(tracks: &[Track], artist: &str, path: &std::path::Path, alike: bool, dice: &mut Dice) -> Vec<Track> {
    let genre = if path.is_file() { genre_of(path) } else { String::new() };
    let mut all: Vec<&Track> = tracks.iter().filter(|t| t.path != path).collect();
    dice.shuffle(&mut all);
    // the same artist's songs are known without opening a file, so they always get a look
    let (kin, rest): (Vec<&Track>, Vec<&Track>) = all.into_iter().partition(|t| kinship((artist, ""), (&t.artist, "")) > 0);
    // (a song without a genre goes with nothing but its own artist: no use reading the others)
    let read = if alike && genre_parts(&genre).is_empty() { 0 } else { READ_AT_ONCE };
    let rest: Vec<(u32, &Track)> = rest.into_iter().take(read).map(|t| (kinship((artist, &genre), (&t.artist, &genre_of(&t.path))), t)).collect();
    if !alike {
        return rest.into_iter().filter(|(k, t)| *k == 0 && t.path.is_file()).map(|(_, t)| t.clone()).collect();
    }
    // about one in three from the same artist, like a radio station would
    let mut near: Vec<(u32, &Track)> = rest.into_iter().filter(|(k, _)| *k > 0).collect();
    near.sort_by_key(|(k, _)| std::cmp::Reverse(*k));
    let (mut near, mut kin) = (near.into_iter().map(|(_, t)| t), kin.into_iter());
    let mut out = Vec::new();
    loop {
        let three = [near.next(), near.next(), kin.next()];
        if three.iter().all(Option::is_none) {
            return out;
        }
        out.extend(three.into_iter().flatten().filter(|t| t.path.is_file()).cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(v: &[&str]) -> HashSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn names(v: Vec<&'static Family>) -> Vec<&'static str> {
        v.into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn different_stays_away_from_the_genre_and_its_neighbours() {
        let away = names(elsewhere(&[152].into(), &HashSet::new(), &[]));
        assert!(!away.contains(&"rock") && !away.contains(&"indie"), "{away:?}");
        assert!(away.contains(&"jazz") && away.contains(&"K-pop and J-pop"));
        // Arijit Singh's genre is "Films/Games" on Deezer: who he goes with tells the rest
        let away = names(elsewhere(&[173].into(), &set(&["pritam", "mithoon"]), &[]));
        assert!(!away.contains(&"film music") && !away.contains(&"Bollywood and Punjabi"), "{away:?}");
    }

    #[test]
    fn different_goes_somewhere_new_each_time() {
        let all = names(elsewhere(&HashSet::new(), &HashSet::new(), &[]));
        assert_eq!(all.len(), FAMILIES.len());
        assert!(!names(elsewhere(&HashSet::new(), &HashSet::new(), &["jazz"])).contains(&"jazz"));
        assert_eq!(names(elsewhere(&HashSet::new(), &HashSet::new(), &all)).len(), all.len(), "been everywhere: start over");
    }

    #[test]
    fn heard_songs_and_other_versions_are_left_out() {
        let songs = vec![
            ("One (Remastered)", "Metallica"),
            ("Walk", "Pantera"),
            ("Walk (Live)", "Pantera"),
            ("Cemetery Gates", "Pantera"),
            ("Fade to Black", "Metallica"),
            ("Fade To Black (Remastered)", "Metallica"),
        ];
        let heard: HashSet<String> = [song_key("One", "Metallica")].into();
        let got = arrange(songs, |s| (s.0.into(), s.1.into()), &heard, "Pantera");
        let titles: Vec<&str> = got.iter().map(|s| s.0).collect();
        assert_eq!(titles, ["Fade to Black", "Walk", "Cemetery Gates"], "nobody twice in a row while there's someone else");
    }

    #[test]
    fn christmas_songs_dont_stand_for_a_genre() {
        assert!(festive("Hard Candy Christmas") && festive("Someday At Christmas") && festive("Santa Tell Me"));
        assert!(!festive("Santana Medley") && !festive("Jolene"));
    }

    #[test]
    fn finds_the_right_artist_among_namesakes() {
        let found = json!({"data": [{"artist": {"id": 5, "name": "Fuel Band Tribute"}}, {"artist": {"id": 1818, "name": "Fuel"}}]});
        assert_eq!(credited(&found, "Fuel").as_deref(), Some("1818"));
        assert_eq!(credited(&found, "Creed"), None);
        assert_eq!(credited(&json!({}), "Fuel"), None);
    }

    #[test]
    fn reads_album_genres_and_skips_missing_ones() {
        assert_eq!(album_genres(&json!({"genre_id": 152, "genres": {"data": [{"id": 152}, {"id": 155}]}})), [152, 155, 152]);
        assert!(album_genres(&json!({"genre_id": -1})).is_empty());
    }

    #[test]
    fn songs_of_your_own_are_compared_by_artist_and_genre() {
        assert!(kinship(("Fuel", "Rock"), ("Seether", "Rock")) > kinship(("Fuel", "Hard Rock"), ("Seether", "Metal")));
        assert!(kinship(("Fuel", "Hard Rock"), ("Seether", "Metal")) > 0);
        assert!(kinship(("Fuel", ""), ("Fuel, Seether", "")) > 0);
        assert_eq!(kinship(("Fuel", "Rock"), ("Miles Davis", "Jazz")), 0);
        assert_eq!(kinship(("Unknown artist", ""), ("Unknown artist", "")), 0, "not knowing who isn't something in common");
        assert_eq!(kinship(("A", "Other"), ("B", "Other")), 0);
        assert!(kinship(("A", "R&B"), ("B", "RnB/Swing")) > 0);
        assert_eq!(kinship(("A", "Trap"), ("B", "Baroque")), 0, "'rap' is a word, not letters in one");
    }

    #[test]
    fn dice_reach_everything() {
        let mut d = Dice::new(42);
        let seen: HashSet<usize> = (0..200).map(|_| d.roll(5)).collect();
        assert_eq!(seen.len(), 5);
    }

    /// Asks Deezer for real: `cargo test -p sono-core similar -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let mut dice = Dice::from_clock();
        for (t, a) in [("Hemorrhage (In My Hands)", "Fuel"), ("Tum Hi Ho", "Arijit Singh"), ("HUMBLE.", "Kendrick Lamar"), ("So What", "Miles Davis")] {
            let show = |v: &[WebTrack]| v.iter().take(8).map(|t| format!("{} - {}", t.title, t.artist)).collect::<Vec<_>>().join("; ");
            let like = arrange(like(t, a).unwrap(), |s| (s.title.clone(), s.artist.clone()), &HashSet::new(), a);
            println!("{t} - {a}\n  next: {}", show(&like));
            assert!(like.len() > 5);
            for _ in 0..2 {
                let (kind, songs) = unlike(t, a, &[], &mut dice).unwrap();
                println!("  different ({kind}): {}", show(&songs));
                assert!(!songs.is_empty());
            }
        }
    }
}

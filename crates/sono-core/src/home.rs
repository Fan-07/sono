//! What's on Discover before you search for anything: stations that start from the songs and
//! artists you play, new records by those artists, and playlists they're on. All of it comes
//! from Deezer, which knows who goes with whom and when records came out.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{self, Want, artist_named, chart_artists, deezer, tracks_of};
use crate::online::{WebTrack, enc};
use crate::search::{AlbumHit, ArtistHit, fold, squash};
use crate::similar::{self, FAMILIES, arrange, festive, mix_of};

/// Somebody you listen to, and the song of theirs you play most.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seed {
    pub artist: String,
    pub song: Option<String>,
}

/// Endless songs around one song or artist. Its songs are only asked for when it's opened.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Station {
    /// The song it starts with. None: it's the artist's.
    pub song: Option<String>,
    pub artist: ArtistHit,
    /// Some of the others on it.
    pub with: Vec<ArtistHit>,
}

/// A record that came out lately.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Release {
    #[serde(flatten)]
    pub album: AlbumHit,
    /// "2026-08-21"
    pub date: String,
    /// "album", "ep" or "single"
    pub kind: String,
}

/// A public playlist whose songs all play in Sono.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mix {
    /// "deezer:1306931615"
    pub id: String,
    pub title: String,
    pub art: Option<String>,
}

/// A few artists you play who go together, in one mix. Like a station, its songs are only asked
/// for when it's opened.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Blend {
    /// The first is "Mix 1".
    pub number: usize,
    pub artists: Vec<ArtistHit>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Home {
    pub blends: Vec<Blend>,
    pub stations: Vec<Station>,
    pub releases: Vec<Release>,
    pub mixes: Vec<Mix>,
}

const STATIONS: usize = 12;
const BLENDS: usize = 6;
/// A record counts as new for this many days.
const NEW_FOR: i64 = 150;

/// Artists to start from when little has been played: well-known ones of the kinds of music
/// somebody said they like, and any artists among those words.
pub fn from_taste(words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for w in words {
        let w = fold(w);
        let kinds: Vec<_> = FAMILIES.iter().filter(|f| fold(f.name) == w || f.words.first() == Some(&w.as_str())).collect();
        let kinds = if kinds.is_empty() { FAMILIES.iter().filter(|f| f.words.contains(&w.as_str())).take(1).collect() } else { kinds };
        out.extend(kinds.iter().flat_map(|f| f.artists.iter().take(3)).map(|a| a.0.to_string()));
    }
    out
}

/// `yours`: who you play, most first. `taste`: artists that go with the words of your taste.
/// Each part is left empty when it can't be had; an error means none of it could.
pub fn home(yours: &[Seed], taste: &[String], today: i64) -> Result<Home, String> {
    let mut seen = HashSet::new();
    let mut seeds: Vec<Seed> = yours.iter().cloned().chain(taste.iter().map(|a| Seed { artist: a.clone(), song: None })).filter(|s| seen.insert(squash(&s.artist))).collect();
    let known = seeds.len();
    if known < STATIONS {
        let chart = match chart_artists(20) {
            Err(e) if known == 0 => return Err(e),
            chart => chart.unwrap_or_default(),
        };
        seeds.extend(chart.into_iter().filter(|a| seen.insert(squash(&a.name))).map(|a| Seed { artist: a.name, song: None }));
    }
    seeds.truncate(STATIONS);
    // new records and playlists go by who's really yours, when that's known
    let close = if known == 0 { seeds.len() } else { known.min(seeds.len()) };

    type Looked = (Option<(Station, Vec<ArtistHit>)>, Vec<Release>, Vec<Mix>);
    let looked: Vec<Looked> = std::thread::scope(|s| {
        let asks: Vec<_> = seeds
            .iter()
            .enumerate()
            .map(|(i, seed)| {
                s.spawn(move || {
                    let Some(artist) = artist_named(&seed.artist) else { return Default::default() };
                    let id = deezer_id(&artist);
                    let releases = if i < close { releases_of(&artist, today) } else { Vec::new() };
                    let mixes = if i < 4 { mixes_with(&id, today) } else { Vec::new() };
                    // every other one starts from a song, the rest from the artist
                    let song = seed.song.clone().filter(|_| i % 2 == 0);
                    (station_of(artist, song), releases, mixes)
                })
            })
            .collect();
        asks.into_iter().map(|a| a.join().unwrap_or_default()).collect()
    });

    let (mut stations, mut releases, mut mixes) = (Vec::new(), Vec::new(), Vec::new());
    let mut circles = Vec::new();
    for (i, (st, re, mi)) in looked.into_iter().enumerate() {
        if let Some((station, like)) = st {
            // (the charts aren't yours)
            if i < known {
                circles.push((station.artist.clone(), like));
            }
            stations.push(station);
        }
        releases.extend(re);
        mixes.push(mi);
    }
    if stations.is_empty() {
        return Err("the catalog can't be reached".into());
    }
    releases.sort_by(|a: &Release, b: &Release| b.date.cmp(&a.date));
    releases.truncate(24);
    Ok(Home { blends: blends_of(&circles), stations, releases, mixes: once_each(mixes, 20) })
}

/// For a search that means an artist: a station of theirs, and playlists they're on.
pub fn featuring(name: &str, id: Option<&str>, today: i64) -> Result<Home, String> {
    let artist = match id.filter(|i| i.starts_with("deezer:")) {
        Some(id) => ArtistHit { name: name.into(), id: Some(id.into()), verified: true, ..Default::default() },
        None => artist_named(name).ok_or("the catalog doesn't know this artist")?,
    };
    let id = deezer_id(&artist);
    let (station, mixes) = std::thread::scope(|s| {
        let mixes = s.spawn(|| mixes_with(&id, today));
        (station_of(artist, None), mixes.join().unwrap_or_default())
    });
    Ok(Home { stations: station.into_iter().map(|(s, _)| s).collect(), mixes, ..Default::default() })
}

/// A station's songs: the one it starts with, then others that go with it. Different each time.
pub fn station_songs(song: Option<&str>, artist: &str, id: Option<&str>) -> Result<Vec<WebTrack>, String> {
    let mix = match id.and_then(|i| i.strip_prefix("deezer:")) {
        Some(id) => mix_of(id)?,
        None => similar::like(song.unwrap_or_default(), artist)?,
    };
    let first = song.and_then(|t| catalog::lookup(&Want { title: t.into(), artist: artist.into(), ..Default::default() })).map(|(t, _)| t);
    let heard = first.iter().map(|t| similar::song_key(&t.title, &t.artist)).collect();
    let rest = arrange(mix, |t| (t.title.clone(), t.artist.clone()), &heard, if first.is_some() { artist } else { "" });
    Ok(first.into_iter().chain(rest).collect())
}

/// A mix's songs: some of `yours` (ones you've played by these artists) between others by them
/// and by artists like them. Different each time.
pub fn blend_songs(artists: &[ArtistHit], yours: Vec<WebTrack>) -> Result<Vec<WebTrack>, String> {
    let asked: Vec<Result<Vec<WebTrack>, String>> = std::thread::scope(|s| {
        let asks: Vec<_> = artists.iter().map(|a| s.spawn(|| mix_of(&deezer_id(a)))).collect();
        asks.into_iter().map(|a| a.join().unwrap_or_else(|_| Err("it stopped".into()))).collect()
    });
    let mut lists = vec![yours];
    let mut failed = None;
    for a in asked {
        match a {
            Ok(songs) => lists.push(songs),
            Err(e) => failed = Some(e),
        }
    }
    if let (1, Some(e)) = (lists.len(), failed) {
        return Err(e);
    }
    let mut songs = arrange(in_turn(lists), |t| (t.title.clone(), t.artist.clone()), &HashSet::new(), "");
    songs.truncate(60);
    Ok(songs)
}

/// The songs of a playlist (`Mix`).
pub fn mix_songs(id: &str) -> Result<Vec<WebTrack>, String> {
    let id = id.strip_prefix("deezer:").unwrap_or(id);
    Ok(tracks_of(&deezer(&format!("/playlist/{}/tracks?limit=300", enc(id)))?))
}

fn deezer_id(a: &ArtistHit) -> String {
    a.id.as_deref().and_then(|i| i.strip_prefix("deezer:")).unwrap_or_default().to_string()
}

/// None when nobody is known to go with the artist: their station would have nothing on it.
/// Everyone who goes with them comes along, closest first.
fn station_of(artist: ArtistHit, song: Option<String>) -> Option<(Station, Vec<ArtistHit>)> {
    let v = deezer(&format!("/artist/{}/related?limit=20", deezer_id(&artist))).ok()?;
    let like: Vec<ArtistHit> = v["data"].as_array()?.iter().filter_map(catalog::artist).collect();
    let with = like.iter().take(3).cloned().collect();
    (!like.is_empty()).then_some((Station { song, artist, with }, like))
}

/// Your artists (most played first, each with who goes with them) in groups that sound alike:
/// up to three of yours, and others like them to make four. Nobody is in two.
fn blends_of(yours: &[(ArtistHit, Vec<ArtistHit>)]) -> Vec<Blend> {
    let knows = |like: &[ArtistHit], a: &ArtistHit| like.iter().any(|x| squash(&x.name) == squash(&a.name));
    let kin = |a: &ArtistHit, b: &ArtistHit| {
        let in_it = |f: &similar::Family, a: &ArtistHit| f.artists.iter().any(|x| squash(x.0) == squash(&a.name));
        FAMILIES.iter().any(|f| in_it(f, a) && in_it(f, b))
    };
    let mut used: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (i, (first, like)) in yours.iter().enumerate() {
        if out.len() == BLENDS {
            break;
        }
        if !used.insert(squash(&first.name)) {
            continue;
        }
        let mut artists = vec![first.clone()];
        for (a, theirs) in &yours[i + 1..] {
            if artists.len() < 3 && (knows(like, a) || knows(theirs, first) || kin(first, a)) && used.insert(squash(&a.name)) {
                artists.push(a.clone());
            }
        }
        for a in like {
            // (one of yours that's left gets a mix of their own)
            if artists.len() < 4 && !yours.iter().any(|(y, _)| squash(&y.name) == squash(&a.name)) && used.insert(squash(&a.name)) {
                artists.push(a.clone());
            }
        }
        out.push(Blend { number: out.len() + 1, artists });
    }
    out
}

fn releases_of(artist: &ArtistHit, today: i64) -> Vec<Release> {
    deezer(&format!("/artist/{}/albums?limit=200", deezer_id(artist))).map(|v| new_ones(&v, &artist.name, today)).unwrap_or_default()
}

/// The records out in the last few months, newest first, two per artist at most, without
/// greatest hits and the like.
fn new_ones(v: &Value, artist: &str, today: i64) -> Vec<Release> {
    let mut out: Vec<Release> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let date = a["release_date"].as_str()?;
            let age = today - days(date)?;
            let kind = a["record_type"].as_str().unwrap_or("album");
            if !(0..=NEW_FOR).contains(&age) || kind == "compile" {
                return None;
            }
            // (an artist's own list doesn't repeat whose it is)
            let mut a = a.clone();
            a["artist"] = serde_json::json!({ "name": artist });
            Some(Release { album: AlbumHit { year: date.get(..4)?.parse().ok(), ..catalog::album_hit(&a)? }, date: date.into(), kind: kind.into() })
        })
        .collect();
    out.sort_by(|a, b| b.date.cmp(&a.date));
    let mut seen = HashSet::new();
    out.retain(|r| seen.insert(squash(&r.album.title)));
    out.truncate(2);
    out
}

fn mixes_with(artist: &str, today: i64) -> Vec<Mix> {
    deezer(&format!("/artist/{artist}/playlists?limit=16")).map(|v| mixes_of(&v, month(today) == 12)).unwrap_or_default()
}

/// Playlists, without the Christmas ones outside December.
fn mixes_of(v: &Value, december: bool) -> Vec<Mix> {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let title = text(&p["title"]);
            let yule = festive(&title) || squash(&title).contains("weihnacht");
            let id = p["id"].as_u64()?;
            let art = ["picture_xl", "picture_big", "picture_medium"].iter().map(|k| text(&p[*k])).find(|u| u.starts_with("https://"));
            (!title.is_empty() && (december || !yule)).then_some(Mix { id: format!("deezer:{id}"), title, art })
        })
        .collect()
}

/// One from each list in turn.
fn in_turn<T>(lists: Vec<Vec<T>>) -> Vec<T> {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut out = Vec::new();
    loop {
        let had = out.len();
        out.extend(lists.iter_mut().filter_map(Iterator::next));
        if out.len() == had {
            return out;
        }
    }
}

fn once_each(lists: Vec<Vec<Mix>>, most: usize) -> Vec<Mix> {
    let mut seen = HashSet::new();
    in_turn(lists).into_iter().filter(|m| seen.insert(m.id.clone())).take(most).collect()
}

/// Today, as days since 1970.
pub fn today() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86_400) as i64)
}

/// "2026-08-21" as days since 1970.
fn days(date: &str) -> Option<i64> {
    let mut p = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // (years start in March here, so a leap day comes last)
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + d - 1 - 719_468)
}

fn month(day: i64) -> i64 {
    let z = day + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    if mp < 10 { mp + 3 } else { mp - 9 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dates_count_up() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(days("2000-03-01"), Some(11_017));
        assert_eq!(days("2024-03-01").unwrap() - days("2024-02-28").unwrap(), 2);
        assert_eq!(days("0000-00-00"), None);
        for (d, m) in [("2026-12-31", 12), ("2027-01-01", 1), ("2024-02-29", 2), ("2025-03-01", 3)] {
            assert_eq!(month(days(d).unwrap()), m, "{d}");
        }
    }

    #[test]
    fn only_new_records_newest_first() {
        let v = json!({ "data": [
            { "id": 1, "title": "Weezer", "release_date": "2026-08-21", "record_type": "album", "cover_xl": "https://x/1" },
            { "id": 2, "title": "Pinkerton", "release_date": "1996-09-24", "record_type": "album" },
            { "id": 3, "title": "C.E.O.", "release_date": "2026-08-05", "record_type": "single" },
            { "id": 4, "title": "c.e.o.", "release_date": "2026-08-04", "record_type": "single" },
            { "id": 5, "title": "Not out yet", "release_date": "2026-12-01", "record_type": "album" },
            { "id": 6, "title": "Hits", "release_date": "2026-08-30", "record_type": "compile" },
        ] });
        let got = new_ones(&v, "Weezer", days("2026-09-10").unwrap());
        let names: Vec<_> = got.iter().map(|r| (r.album.title.as_str(), r.kind.as_str())).collect();
        assert_eq!(names, [("Weezer", "album"), ("C.E.O.", "single")]);
        assert_eq!((got[0].album.artist.as_str(), got[0].album.id.as_deref(), got[0].album.year), ("Weezer", Some("deezer:1"), Some(2026)));
    }

    #[test]
    fn christmas_is_for_december() {
        let v = json!({ "data": [{ "id": 1, "title": "90s Rock" }, { "id": 2, "title": "Christmas Rock Tunes 2024" }, { "id": 3, "title": "Indie Weihnachten" }] });
        assert_eq!(mixes_of(&v, false).iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["90s Rock"]);
        assert_eq!(mixes_of(&v, true).len(), 3);
    }

    #[test]
    fn playlists_take_turns() {
        let m = |id: &str| Mix { id: id.into(), ..Default::default() };
        let got = once_each(vec![vec![m("a"), m("b"), m("c")], vec![m("b"), m("d")]], 3);
        assert_eq!(got.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b", "d"]);
    }

    #[test]
    fn mixes_put_artists_who_go_together_together() {
        let a = |n: &str| ArtistHit { name: n.into(), ..Default::default() };
        let who = |n: &str, like: &[&str]| (a(n), like.iter().map(|n| a(n)).collect::<Vec<_>>());
        let got = blends_of(&[
            who("Weezer", &["Blur", "Pixies", "Cake"]),
            who("Madvillain", &["MF DOOM", "J Dilla"]),
            who("Pavement", &["weezer", "Pixies"]),
            who("MF DOOM", &["Madvillain", "J Dilla", "Nas"]),
        ]);
        let names: Vec<Vec<&str>> = got.iter().map(|b| b.artists.iter().map(|a| a.name.as_str()).collect()).collect();
        assert_eq!(names, [vec!["Weezer", "Pavement", "Blur", "Pixies"], vec!["Madvillain", "MF DOOM", "J Dilla"]]);
        assert_eq!(got[1].number, 2);
        assert!(blends_of(&[]).is_empty());
    }

    #[test]
    fn taste_words_lead_to_artists() {
        let of = |w: &str| from_taste(&[w.to_string()]);
        assert!(of("r&b").contains(&"SZA".to_string()), "{:?}", of("r&b"));
        assert!(of("Rock").contains(&"Metallica".to_string()));
        assert!(of("lofi").contains(&"Nujabes".to_string()));
        assert!(of("zzz").is_empty());
    }
}

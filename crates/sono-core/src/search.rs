//! Search that finds what you meant: the ranking behind Sono's search box.
//!
//! Spotify hasn't published its ranking, but its search team has described the shape of
//! it: (1) *query processing* cleans up and corrects what was typed, (2) *candidate
//! retrieval* gathers a few hundred possible answers fast, and (3) *ranking* orders them
//! using how well each one matches, how popular it is and what this listener plays.
//! Results update on every key press, so a half-typed last word counts as a beginning.
//!
//! Sono does the same, on this computer, over songs from the free libraries and your own
//! files. The online libraries are the "retrieval" step; everything here is steps 1 and 3:
//!
//! - **Match**: each word typed is matched against the song's title, artist, album and
//!   genre, word by word: exactly, as the start of a word (only the last word, the one
//!   still being typed, counts fully this way), or with a typo or two. Accents, case,
//!   "&" vs "and" and "AC/DC" vs "acdc" don't matter. A whole title or artist name typed
//!   exactly scores most of all.
//! - **Coverage**: a song that matches only some of the words sinks, and one that matches
//!   too few is dropped. This is what keeps unrelated songs out.
//! - **Popularity**: more plays rank a little higher, never above a better match.
//! - **You**: songs you've played, artists you play and your own files rank higher.
//! - **Junk**: "type beat"s, snippets, 8D/nightcore/sped-up re-uploads, ringtones, karaoke,
//!   30-second previews and nameless uploads rank much lower unless you searched for them.
//! - **One copy**: the same song from several libraries shows once (the best copy).
//!
//! Then results are grouped the way Spotify shows them: a top result (an artist or a
//! song), songs, artists and albums.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::online::WebTrack;

// ---------------------------------------------------------------- query processing

/// Lowercase, without accents, punctuation turned into spaces ("Beyoncé" -> "beyonce",
/// "AC/DC" -> "ac dc", "Don't" -> "dont", "Ke$ha" -> "kesha", "Simon & Garfunkel" ->
/// "simon and garfunkel"). Brackets are kept as words, unlike `online::norm`.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_alnum = false;
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let next_alnum = chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
        match c {
            // "don't", "m.i.a.", "r.e.m": join, don't split
            '\'' | '’' | '`' | '´' if prev_alnum => continue,
            '.' if prev_alnum && next_alnum => continue,
            '$' if prev_alnum || next_alnum => {
                out.push('s');
                prev_alnum = true;
                continue;
            }
            '&' | '+' => {
                out.push_str(" and ");
                prev_alnum = false;
                continue;
            }
            _ => {}
        }
        if c.is_alphanumeric() {
            for l in c.to_lowercase() {
                match unaccent(l) {
                    Some(r) => out.push_str(r),
                    None => out.push(l),
                }
            }
            prev_alnum = true;
        } else {
            out.push(' ');
            prev_alnum = false;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The plain letter(s) for an accented lowercase letter.
fn unaccent(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'č' | 'ĉ' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' | 'ĝ' => "g",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
        'ł' | 'ľ' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'œ' => "oe",
        'ř' => "r",
        'ś' | 'š' | 'ş' | 'ș' => "s",
        'ß' => "ss",
        'ť' | 'ţ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ž' | 'ź' | 'ż' => "z",
        'þ' => "th",
        _ => return None,
    })
}

/// Letters and digits only, for comparing names that differ in spacing ("lo fi" = "lofi").
pub fn squash(s: &str) -> String {
    fold(s).chars().filter(|c| !c.is_whitespace()).collect()
}

/// Little words that say little about which song is meant.
const STOP: &[&str] = &[
    "the", "a", "an", "of", "and", "by", "to", "in", "on", "feat", "ft", "with", "la", "el", "le",
    "de",
];

/// A search, cleaned up once and matched against many songs.
#[derive(Clone, Debug)]
pub struct Query {
    pub text: String,
    /// `fold`ed.
    pub folded: String,
    pub squashed: String,
    pub words: Vec<String>,
    /// The last word is still being typed (the search box hasn't been "submitted"), so it
    /// counts fully as the start of a word.
    pub typing: bool,
}

impl Query {
    pub fn new(text: &str) -> Query {
        let folded = fold(text);
        let words = folded
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect();
        Query {
            text: text.trim().to_string(),
            squashed: folded.replace(' ', ""),
            folded,
            words,
            typing: true,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// Whether the search itself mentions `word` (so "nightcore" isn't junk when asked for).
    fn mentions(&self, word: &str) -> bool {
        self.folded.split(' ').any(|w| w == word)
            || (word.contains(' ') && self.folded.contains(word))
    }
}

// ---------------------------------------------------------------- matching

/// Edit distance with swapped neighbours counting as one edit ("teh" -> "the"), giving up
/// (returning `max + 1`) once it's clearly more than `max`.
pub fn typo_distance(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let (n, m) = (a.len(), b.len());
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return max + 1;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m].min(max + 1)
}

/// How many typos a word of this length may have and still match.
fn typos_allowed(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

/// How well one typed word matches one word of a name, 0 to 1.
fn word_match(q: &str, w: &str, last_typing: bool) -> f64 {
    if q == w {
        return 1.0;
    }
    let ql = q.chars().count();
    if w.starts_with(q) {
        // the word still being typed: "radi" is "radiohead" in the making
        if last_typing {
            return 0.95;
        }
        // a finished word that's only the start of another ("love" in "lovely") is weaker
        if ql >= 3 {
            return 0.6;
        }
    }
    let allowed = typos_allowed(ql);
    if allowed > 0 {
        let d = typo_distance(q, w, allowed);
        if d <= allowed {
            return if d == 1 { 0.8 } else { 0.65 };
        }
        // a typo in a word still being typed: "radj" -> "radiohead"
        if last_typing && ql >= 4 && w.chars().count() > ql {
            let head: String = w.chars().take(ql).collect();
            if typo_distance(q, &head, 1) <= 1 {
                return 0.7;
            }
        }
    }
    0.0
}

/// The parts of a song search looks at, `fold`ed once.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
}

impl Fields {
    pub fn new(title: &str, artist: &str, album: &str, genre: &str) -> Fields {
        Fields {
            title: fold(title),
            artist: fold(artist),
            album: fold(album),
            genre: fold(genre),
        }
    }
}

/// How each field counts: a word found in the title is worth more than one in the album.
const W_TITLE: f64 = 1.0;
const W_ARTIST: f64 = 0.95;
const W_ALBUM: f64 = 0.6;
const W_GENRE: f64 = 0.45;

/// How well a song matches a search, before popularity and the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Relevance {
    /// 0 to 1: the share of the search's words the song matches (weighted by how well).
    pub coverage: f64,
    /// Extra for whole-name matches: the title or artist typed exactly, or "artist title".
    pub whole: f64,
    /// The search is this song's artist's name (or the start of it).
    pub artist_named: bool,
}

impl Relevance {
    pub fn score(&self) -> f64 {
        self.coverage + self.whole
    }
}

pub fn relevance(q: &Query, f: &Fields) -> Relevance {
    if q.is_empty() {
        return Relevance::default();
    }
    let fields: [(&str, f64); 4] = [
        (&f.title, W_TITLE),
        (&f.artist, W_ARTIST),
        (&f.album, W_ALBUM),
        (&f.genre, W_GENRE),
    ];
    let split: Vec<(Vec<&str>, f64)> = fields
        .iter()
        .map(|(t, w)| (t.split(' ').filter(|x| !x.is_empty()).collect(), *w))
        .collect();
    let last = q.words.len() - 1;
    let mut got = 0.0;
    let mut weight = 0.0;
    for (i, qw) in q.words.iter().enumerate() {
        let wt = if STOP.contains(&qw.as_str()) && q.words.len() > 1 {
            0.3
        } else {
            1.0
        };
        let typing = q.typing && i == last;
        let mut best: f64 = 0.0;
        for (words, fw) in &split {
            for w in words {
                let m = word_match(qw, w, typing) * fw;
                if m > best {
                    best = m;
                }
            }
        }
        got += best * wt;
        weight += wt;
    }
    let coverage = if weight > 0.0 { got / weight } else { 0.0 };

    let sq = &q.squashed;
    let st: String = f.title.replace(' ', "");
    let sa: String = f.artist.replace(' ', "");
    let mut whole: f64 = 0.0;
    if !sq.is_empty() {
        if st == *sq {
            whole = whole.max(0.5);
        } else if q.typing && sq.len() >= 2 && st.starts_with(sq.as_str()) {
            whole = whole.max(0.3);
        }
        if sa == *sq {
            whole = whole.max(0.45);
        } else if q.typing && sq.len() >= 2 && sa.starts_with(sq.as_str()) {
            whole = whole.max(0.25);
        }
        // "kito alive" or "alive kito"
        let at = format!("{sa}{st}");
        let ta = format!("{st}{sa}");
        if !sa.is_empty() && (at == *sq || ta == *sq) {
            whole = whole.max(0.55);
        } else if q.typing && !sa.is_empty() && sq.len() > sa.len() && at.starts_with(sq.as_str()) {
            whole = whole.max(0.35);
        }
    }
    // a title made mostly of other words is a weaker match: "Alive" beats
    // "Alive and Kicking in the Summer Night" for "alive"
    let tw = f.title.split(' ').filter(|w| !w.is_empty()).count();
    let extra = tw.saturating_sub(q.words.len()) as f64;
    let tidy = -(extra.min(6.0) * 0.015);
    let artist_named = !sa.is_empty()
        && sq.len() >= 2
        && (sa == *sq || (q.typing && sa.starts_with(sq.as_str()) && sq.len() * 2 >= sa.len()));
    Relevance {
        coverage,
        whole: whole + tidy,
        artist_named,
    }
}

// ---------------------------------------------------------------- junk

/// Words that mark re-uploads, snippets and other things that are rarely what anyone
/// searching wanted, with how much they cost.
const JUNK: &[(&str, f64)] = &[
    ("type beat", 0.45),
    ("ringtone", 0.5),
    ("snippet", 0.4),
    ("8d", 0.35),
    ("8d audio", 0.4),
    ("nightcore", 0.35),
    ("sped up", 0.3),
    ("speed up", 0.3),
    ("slowed", 0.3),
    ("reverb", 0.15),
    ("bass boosted", 0.35),
    ("karaoke", 0.35),
    ("leak", 0.25),
    ("leaked", 0.25),
    ("preview", 0.25),
    ("teaser", 0.25),
    ("sample pack", 0.4),
    ("drum kit", 0.4),
    ("loop kit", 0.4),
    ("free download", 0.1),
    ("untitled", 0.15),
    ("test", 0.15),
    ("demo", 0.08),
    ("cover", 0.12),
    ("tribute", 0.15),
    ("remix", 0.06),
    ("instrumental", 0.08),
    ("unreleased", 0.1),
];

/// How much a song looks like junk for this search, 0 (fine) and up.
pub fn junk(q: &Query, f: &Fields, duration: f64) -> f64 {
    let hay = format!(" {} {} ", f.title, f.artist);
    let mut cost: f64 = 0.0;
    for (word, c) in JUNK {
        if !q.mentions(word) && hay.contains(&format!(" {word} ")) {
            cost = cost.max(*c) + c * 0.25;
        }
    }
    let longform = [
        "mix", "set", "live", "album", "full", "concert", "hour", "hours", "dj", "podcast",
        "episode", "sleep",
    ]
    .iter()
    .any(|w| q.mentions(w));
    if duration > 0.0 {
        if duration < 30.0 {
            cost += 0.45;
        } else if duration < 60.0 {
            cost += 0.15;
        } else if duration > 15.0 * 60.0 && !longform {
            cost += 0.12;
        }
    }
    if f.artist.is_empty() || f.artist == "unknown artist" || f.artist == "unknown" {
        cost += 0.1;
    }
    if f.title.is_empty() {
        cost += 0.3;
    }
    cost.min(1.0)
}

/// Shouting titles, #hashtag spam and emoji walls look like spam uploads.
pub fn spammy(raw_title: &str) -> f64 {
    let letters: Vec<char> = raw_title.chars().filter(|c| c.is_alphabetic()).collect();
    let upper = letters.iter().filter(|c| c.is_uppercase()).count();
    let mut cost = 0.0;
    if letters.len() > 14 && upper * 10 > letters.len() * 8 {
        cost += 0.05;
    }
    let tags = raw_title.matches('#').count();
    let emoji = raw_title.chars().filter(|c| (*c as u32) >= 0x1F300).count();
    if tags + emoji >= 3 {
        cost += 0.12;
    }
    if raw_title.chars().count() > 90 {
        cost += 0.06;
    }
    cost
}

// ---------------------------------------------------------------- you

/// What this listener plays, to rank their kind of thing higher.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Taste {
    /// Plays per song id.
    pub songs: HashMap<String, u32>,
    /// Plays per artist (`squash`ed).
    pub artists: HashMap<String, u32>,
    /// Artists with songs in this computer's library (`squash`ed).
    pub library_artists: HashSet<String>,
}

impl Taste {
    fn boost(&self, id: &str, artist_squashed: &str) -> f64 {
        let mut b = 0.0;
        if let Some(&n) = self.songs.get(id) {
            b += 0.12 + 0.04 * (n as f64).ln_1p().min(3.0);
        }
        if let Some(&n) = self.artists.get(artist_squashed) {
            b += 0.05 + 0.02 * (n as f64).ln_1p().min(3.0);
        } else if self.library_artists.contains(artist_squashed) {
            b += 0.05;
        }
        b
    }
}

// ---------------------------------------------------------------- ranking

/// A song ready to be ranked: an online one, or one of your files.
#[derive(Clone, Debug)]
pub struct Candidate<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub genre: &'a str,
    pub duration: f64,
    pub plays: Option<u64>,
    pub local: bool,
}

impl<'a> Candidate<'a> {
    pub fn web(t: &'a WebTrack) -> Candidate<'a> {
        Candidate {
            id: &t.id,
            title: &t.title,
            artist: &t.artist,
            album: &t.album,
            genre: t.genre.as_deref().unwrap_or(""),
            duration: t.duration,
            plays: t.plays,
            local: false,
        }
    }
}

/// A ranked song's score, and its parts (for tests and tuning).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scored {
    pub score: f64,
    pub relevance: Relevance,
    pub junk: f64,
}

/// The fewest of the search's words a song must match to be shown at all.
pub const MIN_COVERAGE: f64 = 0.5;

/// Score one song. `pop` is its popularity, 0 to 1 (see `popularity`).
pub fn score(q: &Query, c: &Candidate, pop: f64, taste: &Taste) -> Scored {
    let f = Fields::new(c.title, c.artist, c.album, c.genre);
    let r = relevance(q, &f);
    let j = junk(q, &f, c.duration) + spammy(c.title);
    let mut s = r.score() + pop * 0.3 - j + taste.boost(c.id, &f.artist.replace(' ', ""));
    if c.local {
        // your own copy: plays instantly, works offline
        s += 0.06;
    }
    Scored {
        score: s,
        relevance: r,
        junk: j,
    }
}

/// Plays on a 0-1 scale where the most played song in the set is 1 (a log scale, so a
/// million plays isn't a thousand times better than a thousand). Songs from libraries
/// that don't count plays get a middling 0.3.
pub fn popularity(plays: Option<u64>, most: u64) -> f64 {
    match plays {
        None => 0.3,
        Some(p) if most > 0 => (p as f64).ln_1p() / (most as f64).ln_1p(),
        Some(_) => 0.0,
    }
}

/// A key that's the same for every copy of a song: title (without "(feat. …)" and
/// such) and the first artist named.
pub fn same_song_key(title: &str, artist: &str) -> String {
    let t = squash(&crate::online::norm(title));
    let first = artist.split([',', '&', '/', ';']).next().unwrap_or(artist);
    let first = first
        .split(" feat")
        .next()
        .unwrap_or(first)
        .split(" ft.")
        .next()
        .unwrap_or(first)
        .split(" x ")
        .next()
        .unwrap_or(first);
    format!("{t}|{}", squash(first))
}

/// Which of two copies of the same song to keep.
fn better_copy(a: &WebTrack, b: &WebTrack) -> bool {
    let rank = |t: &WebTrack| {
        (
            t.downloadable,
            t.art.is_some(),
            t.plays.unwrap_or(0),
            t.duration > 0.0,
        )
    };
    rank(a) > rank(b)
}

/// Rank songs for a search, best first: one copy of each, junk and poor matches dropped
/// (unless that would leave almost nothing).
pub fn rank_tracks(q: &Query, tracks: Vec<WebTrack>, taste: &Taste) -> Vec<(WebTrack, Scored)> {
    if q.is_empty() {
        return tracks.into_iter().map(|t| (t, Scored::default())).collect();
    }
    let most = tracks.iter().filter_map(|t| t.plays).max().unwrap_or(0);
    let mut scored: Vec<(WebTrack, Scored)> = tracks
        .into_iter()
        .map(|t| {
            let s = score(q, &Candidate::web(&t), popularity(t.plays, most), taste);
            (t, s)
        })
        .collect();
    // one copy per song: the best-scoring one, borrowing the others' strengths
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut keep: Vec<(WebTrack, Scored)> = Vec::with_capacity(scored.len());
    for (t, s) in scored.drain(..) {
        let key = same_song_key(&t.title, &t.artist);
        match by_key.get(&key) {
            Some(&i) => {
                let (kt, ks) = &mut keep[i];
                let plays = kt.plays.max(t.plays);
                if better_copy(&t, kt) {
                    let art = kt.art.take();
                    *kt = t;
                    if kt.art.is_none() {
                        kt.art = art;
                    }
                }
                kt.plays = plays;
                if s.score > ks.score {
                    *ks = s;
                }
            }
            None => {
                by_key.insert(key, keep.len());
                keep.push((t, s));
            }
        }
    }
    let good = keep
        .iter()
        .filter(|(_, s)| s.relevance.coverage >= MIN_COVERAGE && s.junk < 0.6)
        .count();
    if good >= 5 {
        keep.retain(|(_, s)| s.relevance.coverage >= MIN_COVERAGE && s.junk < 0.6);
    } else {
        keep.retain(|(_, s)| s.relevance.coverage >= 0.3);
    }
    // stable: equal scores keep the libraries' own order
    keep.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    keep
}

// ---------------------------------------------------------------- grouping

/// An artist found by a search.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ArtistHit {
    pub name: String,
    /// A picture: their profile picture when a library has one, else a song's cover.
    pub art: Option<String>,
    /// Songs of theirs in these results.
    pub songs: usize,
    /// Plays of those songs, or followers where a library says.
    pub plays: u64,
    pub followers: Option<u64>,
    /// "audius:123" when the artist has a page on a library (to list all their songs).
    pub id: Option<String>,
    /// A real, released artist (from the catalog), not just an account on a library.
    pub verified: bool,
    #[serde(skip)]
    pub score: f64,
}

/// An album (or concert, or collection) found by a search.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AlbumHit {
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub tracks: Vec<WebTrack>,
    #[serde(skip)]
    pub score: f64,
}

/// The one result shown big at the top.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Top {
    Artist(ArtistHit),
    Song(WebTrack),
    /// One of your own files: its library id.
    Local {
        id: String,
    },
}

/// Everything a search found, grouped like Spotify's results page.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Results {
    pub top: Option<Top>,
    pub tracks: Vec<WebTrack>,
    pub artists: Vec<ArtistHit>,
    pub albums: Vec<AlbumHit>,
    /// Your own songs that match, as library ids, best first.
    pub local: Vec<String>,
}

/// Artists found in ranked songs, plus artist profiles a library returned. Only artists
/// whose name matches the search count (a song matching on its title doesn't make its
/// artist a result).
pub fn group_artists(
    q: &Query,
    ranked: &[(WebTrack, Scored)],
    profiles: &[ArtistHit],
) -> Vec<ArtistHit> {
    let mut by: HashMap<String, ArtistHit> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (t, s) in ranked {
        if t.artist.trim().is_empty() {
            continue;
        }
        let key = squash(&t.artist);
        let e = by.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            ArtistHit {
                name: t.artist.clone(),
                ..Default::default()
            }
        });
        e.songs += 1;
        e.plays += t.plays.unwrap_or(0);
        if e.art.is_none() {
            e.art = t.art.clone();
        }
        e.score = e.score.max(s.score);
    }
    for p in profiles {
        let key = squash(&p.name);
        match by.get_mut(&key) {
            Some(e) => {
                e.id = p.id.clone().or(e.id.take());
                e.followers = p.followers.or(e.followers);
                if p.art.is_some() {
                    e.art = p.art.clone();
                }
            }
            None => {
                order.push(key.clone());
                by.insert(key, p.clone());
            }
        }
    }
    let mut out: Vec<ArtistHit> = order
        .into_iter()
        .filter_map(|k| by.remove(&k))
        .filter_map(|mut a| {
            let f = Fields::new("", &a.name, "", "");
            let r = relevance(q, &f);
            // the name has to be what was typed, or close: not just share one word
            if r.coverage < 0.75 && r.whole < 0.2 {
                return None;
            }
            let fame =
                (a.followers.unwrap_or(0) as f64).ln_1p() / 16.0 + (a.plays as f64).ln_1p() / 40.0;
            a.score = r.score() + fame.min(0.4) + (a.songs as f64).min(5.0) * 0.01;
            Some(a)
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(10);
    out
}

/// Albums among the ranked songs (songs that came from an album or concert on their
/// library), where the album's title or artist matches the search.
pub fn group_albums(q: &Query, ranked: &[(WebTrack, Scored)]) -> Vec<AlbumHit> {
    let mut by: HashMap<String, AlbumHit> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (t, s) in ranked {
        let a = t.album.trim();
        if a.is_empty()
            || matches!(
                a,
                "Audius" | "Openverse" | "ccMixter" | "Jamendo" | "Internet Archive"
            )
        {
            continue;
        }
        let key = format!("{}|{}", squash(a), squash(&t.artist));
        let e = by.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            AlbumHit {
                title: a.to_string(),
                artist: t.artist.clone(),
                ..Default::default()
            }
        });
        if e.art.is_none() {
            e.art = t.art.clone();
        }
        e.tracks.push(t.clone());
        e.score = e.score.max(s.score * 0.5);
    }
    let mut out: Vec<AlbumHit> = order
        .into_iter()
        .filter_map(|k| by.remove(&k))
        .filter_map(|mut a| {
            let r = relevance(q, &Fields::new(&a.title, &a.artist, "", ""));
            if r.coverage < MIN_COVERAGE {
                return None;
            }
            a.score += r.score();
            Some(a)
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    out.truncate(10);
    out
}

/// Pick the top result: the artist when the search is an artist's name (Spotify shows
/// the artist, not one of their songs), otherwise the best song, yours or online.
pub fn pick_top(
    q: &Query,
    ranked: &[(WebTrack, Scored)],
    artists: &[ArtistHit],
    local_best: Option<(&str, f64)>,
) -> Option<Top> {
    let song = ranked.first();
    let artist = artists.first();
    if let Some(a) = artist {
        let named = relevance(q, &Fields::new("", &a.name, "", ""));
        let exact = squash(&a.name) == q.squashed;
        let song_exact = song.is_some_and(|(t, _)| squash(&t.title) == q.squashed);
        // an exact artist name wins unless a song is called exactly that too and is the
        // better match overall; a half-typed name wins when nothing matches as well
        if (exact && !song_exact)
            || (named.whole >= 0.25
                && song.is_none_or(|(t, s)| {
                    squash(&t.artist) == squash(&a.name) || s.relevance.whole < named.whole
                }))
        {
            return Some(Top::Artist(a.clone()));
        }
    }
    match (song, local_best) {
        (Some((_, s)), Some((id, ls))) if ls >= s.score => Some(Top::Local { id: id.to_string() }),
        (None, Some((id, _))) => Some(Top::Local { id: id.to_string() }),
        (Some((t, _)), _) => Some(Top::Song(t.clone())),
        (None, None) => artist.cloned().map(Top::Artist),
    }
}

/// Rank and group everything a search found. `local` are your own songs that matched,
/// already scored (see `score`), best first.
pub fn results(
    q: &Query,
    tracks: Vec<WebTrack>,
    profiles: &[ArtistHit],
    local: Vec<(String, f64)>,
    taste: &Taste,
) -> Results {
    let ranked = rank_tracks(q, tracks, taste);
    let artists = group_artists(q, &ranked, profiles);
    let albums = group_albums(q, &ranked);
    let top = pick_top(
        q,
        &ranked,
        &artists,
        local.first().map(|(id, s)| (id.as_str(), *s)),
    );
    let mut tracks: Vec<WebTrack> = ranked.into_iter().map(|(t, _)| t).collect();
    tracks.truncate(80);
    Results {
        top,
        tracks,
        artists,
        albums,
        local: local.into_iter().map(|(id, _)| id).collect(),
    }
}

// ---------------------------------------------------------------- cache

/// What recent searches found, so asking again (or going back a page) is instant, and
/// so while a longer search is on its way, the shorter one's songs can be ranked for it
/// straight away ("radioh" shows what "radio" found while Sono asks for "radioh").
pub struct Cache {
    entries: HashMap<String, CacheEntry>,
    cap: usize,
    ttl: std::time::Duration,
}

struct CacheEntry {
    at: std::time::Instant,
    folded: String,
    tracks: Vec<WebTrack>,
    artists: Vec<ArtistHit>,
}

impl Default for Cache {
    fn default() -> Cache {
        Cache::new(300, std::time::Duration::from_secs(20 * 60))
    }
}

impl Cache {
    pub fn new(cap: usize, ttl: std::time::Duration) -> Cache {
        Cache {
            entries: HashMap::new(),
            cap: cap.max(1),
            ttl,
        }
    }

    fn key(scope: &str, folded: &str) -> String {
        format!("{scope}\u{1}{folded}")
    }

    /// A complete earlier answer to this exact search (`scope` is which libraries were
    /// asked), if it's recent.
    pub fn get(&self, scope: &str, q: &Query) -> Option<(Vec<WebTrack>, Vec<ArtistHit>)> {
        let e = self.entries.get(&Cache::key(scope, &q.folded))?;
        (e.at.elapsed() < self.ttl).then(|| (e.tracks.clone(), e.artists.clone()))
    }

    pub fn put(&mut self, scope: &str, q: &Query, tracks: Vec<WebTrack>, artists: Vec<ArtistHit>) {
        if q.is_empty() {
            return;
        }
        if self.entries.len() >= self.cap {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.at)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.entries.remove(&k);
            }
        }
        self.entries.insert(
            Cache::key(scope, &q.folded),
            CacheEntry {
                at: std::time::Instant::now(),
                folded: q.folded.clone(),
                tracks,
                artists,
            },
        );
    }

    /// Songs from the closest recent search: one this search starts with (typing on) or
    /// one that starts with this search (deleting back), the longest such.
    pub fn nearest(&self, scope: &str, q: &Query) -> Option<(Vec<WebTrack>, Vec<ArtistHit>)> {
        let prefix = format!("{scope}\u{1}");
        self.entries
            .iter()
            .filter(|(k, e)| {
                k.starts_with(&prefix) && e.at.elapsed() < self.ttl && e.folded.len() >= 2
            })
            .filter(|(_, e)| q.folded.starts_with(&e.folded) || e.folded.starts_with(&q.folded))
            .max_by_key(|(_, e)| (q.folded.starts_with(&e.folded), e.folded.len()))
            .map(|(_, e)| (e.tracks.clone(), e.artists.clone()))
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wt(id: &str, title: &str, artist: &str, plays: Option<u64>, duration: f64) -> WebTrack {
        WebTrack {
            id: id.into(),
            source: "audius".into(),
            title: title.into(),
            artist: artist.into(),
            duration,
            stream: format!("https://x/{id}"),
            plays,
            ..Default::default()
        }
    }

    fn typed(s: &str) -> Query {
        Query::new(s)
    }

    fn submitted(s: &str) -> Query {
        Query {
            typing: false,
            ..Query::new(s)
        }
    }

    fn titles(r: &[(WebTrack, Scored)]) -> Vec<&str> {
        r.iter().map(|(t, _)| t.title.as_str()).collect()
    }

    #[test]
    fn folds_names() {
        assert_eq!(fold("Beyoncé"), "beyonce");
        assert_eq!(fold("AC/DC"), "ac dc");
        assert_eq!(squash("AC/DC"), "acdc");
        assert_eq!(fold("Don't Stop Me Now"), "dont stop me now");
        assert_eq!(fold("Ke$ha"), "kesha");
        assert_eq!(fold("A$AP Rocky"), "asap rocky");
        assert_eq!(fold("Simon & Garfunkel"), "simon and garfunkel");
        assert_eq!(fold("M.I.A."), "mia");
        assert_eq!(fold("Sigur Rós — Hoppípolla"), "sigur ros hoppipolla");
        assert_eq!(fold("Mötley Crüe"), "motley crue");
        assert_eq!(fold("  lo-fi   beats "), "lo fi beats");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("周杰伦"), "周杰伦", "other scripts are kept");
    }

    #[test]
    fn counts_typos() {
        assert_eq!(typo_distance("radiohead", "radiohead", 2), 0);
        assert_eq!(typo_distance("radiohed", "radiohead", 2), 1);
        assert_eq!(
            typo_distance("teh", "the", 1),
            1,
            "swapped letters are one typo"
        );
        assert_eq!(typo_distance("kitten", "sitting", 3), 3);
        assert_eq!(typo_distance("abc", "xyzxyz", 2), 3, "gives up early");
    }

    #[test]
    fn short_words_need_to_be_spelled_right() {
        assert_eq!(word_match("cat", "car", false), 0.0);
        assert!(word_match("beatles", "beatels", false) > 0.7);
        assert!(
            word_match("radj", "radiohead", true) > 0.6,
            "a typo in a word being typed"
        );
        assert_eq!(word_match("radj", "radiohead", false), 0.0);
    }

    #[test]
    fn half_typed_words_count_as_the_start_of_a_word() {
        let q = typed("bohemian rhap");
        let r = relevance(&q, &Fields::new("Bohemian Rhapsody", "Queen", "", ""));
        assert!(r.coverage > 0.95, "{r:?}");
        let q = submitted("bohemian rhap");
        let r2 = relevance(&q, &Fields::new("Bohemian Rhapsody", "Queen", "", ""));
        assert!(
            r2.coverage < r.coverage,
            "only the word being typed is a full beginning"
        );
    }

    #[test]
    fn exact_title_beats_a_longer_one() {
        let q = submitted("alive");
        let tracks = vec![
            wt(
                "1",
                "Alive and Kicking All Night Long",
                "Band",
                Some(100),
                200.0,
            ),
            wt("2", "Alive", "Someone", Some(100), 200.0),
        ];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(titles(&r), ["Alive", "Alive and Kicking All Night Long"]);
    }

    #[test]
    fn title_and_artist_together() {
        let q = submitted("kito alive");
        let tracks = vec![
            wt("1", "Alive", "Somebody Else", Some(900_000), 200.0),
            wt("2", "Kito Mix 2019", "DJ Thing", Some(900_000), 200.0),
            wt("3", "Alive", "Kito", Some(10), 200.0),
        ];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(
            r[0].0.id,
            "3",
            "{:?}",
            r.iter()
                .map(|(t, s)| (&t.title, &t.artist, s.score))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn unrelated_songs_are_left_out() {
        let q = submitted("midnight city");
        let mut tracks = vec![
            wt("1", "Midnight City", "M83", Some(10), 240.0),
            wt("2", "City Lights", "A", Some(10), 240.0),
            wt("3", "Midnight Drive", "B", Some(10), 240.0),
            wt("4", "Sunny Day", "C", Some(10_000_000), 240.0),
            wt("5", "Totally Different", "D", Some(10_000_000), 240.0),
        ];
        for i in 0..5 {
            tracks.push(wt(
                &format!("m{i}"),
                &format!("Midnight City Remix {i}"),
                "E",
                Some(10),
                240.0,
            ));
        }
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1");
        let ids: Vec<&str> = r.iter().map(|(t, _)| t.id.as_str()).collect();
        assert!(
            !ids.contains(&"4") && !ids.contains(&"5"),
            "popular but unrelated songs stay out: {ids:?}"
        );
    }

    #[test]
    fn typos_still_find_the_song() {
        let q = submitted("bohemain rapsody");
        let r = rank_tracks(
            &q,
            vec![
                wt("1", "Something Else", "X", None, 200.0),
                wt("2", "Bohemian Rhapsody", "Queen", None, 300.0),
            ],
            &Taste::default(),
        );
        assert_eq!(r[0].0.id, "2");
    }

    #[test]
    fn junk_sinks_unless_asked_for() {
        let q = submitted("blinding lights");
        let tracks = vec![
            wt(
                "1",
                "Blinding Lights (Sped Up)",
                "Fan",
                Some(5_000_000),
                150.0,
            ),
            wt(
                "2",
                "Blinding Lights Type Beat",
                "Prod",
                Some(5_000_000),
                150.0,
            ),
            wt("3", "Blinding Lights", "Singer", Some(1_000), 200.0),
            wt("4", "Blinding Lights snippet", "Singer", Some(1_000), 20.0),
        ];
        let r = rank_tracks(&q, tracks.clone(), &Taste::default());
        assert_eq!(
            r[0].0.id,
            "3",
            "{:?}",
            r.iter()
                .map(|(t, s)| (&t.title, s.score))
                .collect::<Vec<_>>()
        );
        let q = submitted("blinding lights sped up");
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1", "asked for it, got it");
    }

    #[test]
    fn popularity_breaks_ties_not_matches() {
        let q = submitted("ocean eyes");
        let tracks = vec![
            wt("1", "Ocean Eyes", "Obscure", Some(5), 200.0),
            wt("2", "Ocean Eyes", "Famous", Some(5_000_000), 200.0),
        ];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "2");
        let tracks = vec![
            wt("1", "Ocean Eyes", "Obscure", Some(5), 200.0),
            wt("2", "Ocean Waves", "Famous", Some(5_000_000), 200.0),
        ];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1", "a better match beats more plays");
    }

    #[test]
    fn your_plays_count() {
        let q = submitted("rain");
        let tracks = vec![
            wt("1", "Rain", "Artist A", Some(100), 200.0),
            wt("2", "Rain", "Artist B", Some(100), 200.0),
        ];
        let mut taste = Taste::default();
        taste.artists.insert("artistb".into(), 12);
        let r = rank_tracks(&q, tracks, &taste);
        assert_eq!(r[0].0.id, "2");
    }

    #[test]
    fn same_song_from_two_libraries_shows_once() {
        let q = submitted("relay");
        let mut a = wt("audius:1", "Relay", "Mira Vale", Some(500), 200.0);
        a.art = Some("https://art".into());
        let mut b = wt(
            "archive:x/relay.mp3",
            "Relay (feat. Someone)",
            "Mira Vale",
            None,
            200.0,
        );
        b.downloadable = true;
        let r = rank_tracks(&q, vec![a, b], &Taste::default());
        assert_eq!(r.len(), 1);
        assert_eq!(
            r[0].0.id, "archive:x/relay.mp3",
            "the downloadable copy wins"
        );
        assert_eq!(
            r[0].0.art.as_deref(),
            Some("https://art"),
            "and keeps the other's cover"
        );
        assert_eq!(r[0].0.plays, Some(500));
    }

    #[test]
    fn an_artists_name_puts_the_artist_on_top() {
        let q = submitted("kito");
        let tracks = vec![
            wt("1", "Kito Dreams", "Other", Some(10), 200.0),
            wt("2", "Alive", "Kito", Some(1000), 200.0),
            wt("3", "Tremble", "Kito", Some(500), 200.0),
        ];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        match r.top {
            Some(Top::Artist(a)) => {
                assert_eq!(a.name, "Kito");
                assert_eq!(a.songs, 2);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            r.artists.len(),
            1,
            "'Other' isn't an artist result for 'kito'"
        );
    }

    #[test]
    fn a_songs_name_puts_the_song_on_top() {
        let q = submitted("tremble");
        let tracks = vec![
            wt("2", "Alive", "Kito", Some(1000), 200.0),
            wt("3", "Tremble", "Kito", Some(500), 200.0),
        ];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        assert!(
            matches!(&r.top, Some(Top::Song(t)) if t.id == "3"),
            "{:?}",
            r.top
        );
        assert!(r.artists.is_empty());
    }

    #[test]
    fn half_typed_artist_on_top() {
        let q = typed("radioh");
        let tracks = vec![
            wt("1", "Creep", "Radiohead", Some(1000), 200.0),
            wt("2", "Radio", "Someone", Some(10), 200.0),
        ];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        assert!(
            matches!(&r.top, Some(Top::Artist(a)) if a.name == "Radiohead"),
            "{:?}",
            r.top
        );
    }

    #[test]
    fn artist_profiles_bring_pictures_and_pages() {
        let q = submitted("kito");
        let tracks = vec![wt("2", "Alive", "Kito", Some(1000), 200.0)];
        let p = ArtistHit {
            name: "KITO".into(),
            art: Some("https://pfp".into()),
            followers: Some(5000),
            id: Some("audius:9".into()),
            ..Default::default()
        };
        let r = results(&q, tracks, &[p], vec![], &Taste::default());
        let a = &r.artists[0];
        assert_eq!(
            (a.art.as_deref(), a.id.as_deref(), a.songs),
            (Some("https://pfp"), Some("audius:9"), 1)
        );
    }

    #[test]
    fn your_own_song_can_be_the_top_result() {
        let q = submitted("relay");
        let r = results(
            &q,
            vec![wt("1", "Relay", "X", Some(1), 200.0)],
            &[],
            vec![("mine".into(), 5.0)],
            &Taste::default(),
        );
        assert_eq!(r.top, Some(Top::Local { id: "mine".into() }));
        assert_eq!(r.local, ["mine"]);
    }

    #[test]
    fn albums_group_their_songs() {
        let q = submitted("dark side");
        let mut a = wt("a1", "Speak to Me", "Floydish", None, 200.0);
        a.album = "Dark Side Live 1999".into();
        let mut b = wt("a2", "Breathe", "Floydish", None, 200.0);
        b.album = "Dark Side Live 1999".into();
        let mut c = wt("a3", "Dark Side", "Someone", None, 200.0);
        c.album = "Audius".into();
        let ranked: Vec<(WebTrack, Scored)> = vec![a, b, c]
            .into_iter()
            .map(|t| (t, Scored::default()))
            .collect();
        let al = group_albums(&q, &ranked);
        assert_eq!(al.len(), 1);
        assert_eq!(al[0].tracks.len(), 2);
    }

    #[test]
    fn short_previews_and_nameless_uploads_count_as_junk() {
        let q = submitted("song");
        let f = Fields::new("Song", "", "", "");
        assert!(junk(&q, &f, 20.0) > 0.5);
        assert!(junk(&q, &Fields::new("Song", "Artist", "", ""), 200.0) < 0.01);
        assert!(
            junk(
                &submitted("lofi mix"),
                &Fields::new("Lofi Mix", "A", "", ""),
                3600.0
            ) < 0.01,
            "an hour-long mix is fine when asked for"
        );
        assert!(spammy("🔥🔥🔥 #trap #beat NEW") > 0.1);
    }

    #[test]
    fn same_song_keys() {
        assert_eq!(
            same_song_key("Relay (feat. Z)", "Mira Vale"),
            same_song_key("relay", "Mira Vale & Friend")
        );
        assert_ne!(
            same_song_key("Relay", "Mira Vale"),
            same_song_key("Relay", "Other")
        );
    }

    #[test]
    fn cache_answers_again_and_helps_longer_searches() {
        let mut c = Cache::new(2, std::time::Duration::from_secs(60));
        let radio = vec![wt("1", "Creep", "Radiohead", None, 200.0)];
        c.put("all", &typed("radio"), radio.clone(), vec![]);
        assert_eq!(
            c.get("all", &typed("Radio")).unwrap().0,
            radio,
            "same search, any case"
        );
        assert!(
            c.get("audius", &typed("radio")).is_none(),
            "other libraries asked: not the same"
        );
        assert_eq!(
            c.nearest("all", &typed("radiohe")).unwrap().0,
            radio,
            "typing on"
        );
        assert_eq!(
            c.nearest("all", &typed("rad")).unwrap().0,
            radio,
            "deleting back"
        );
        assert!(c.nearest("all", &typed("jazz")).is_none());
        c.put("all", &typed("a1"), vec![], vec![]);
        c.put("all", &typed("a2"), vec![], vec![]);
        assert!(
            c.get("all", &typed("radio")).is_none(),
            "oldest goes when full"
        );
        let old = Cache::new(5, std::time::Duration::ZERO);
        assert!(old.get("all", &typed("radio")).is_none());
    }

    #[test]
    fn stop_words_matter_less() {
        let q = submitted("the weeknd");
        let r = rank_tracks(
            &q,
            vec![
                wt("1", "The Hills", "Someone", None, 200.0),
                wt("2", "Starboy", "The Weeknd", None, 200.0),
            ],
            &Taste::default(),
        );
        assert_eq!(r[0].0.id, "2");
    }
}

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
//! - **One copy**: the same song from several libraries shows once (the best copy). A
//!   catalog song and a free full copy of it become one: the free copy plays, under the
//!   catalog's name, cover and popularity.
//! - **Who's real**: the catalog (see `catalog`) knows the released songs and real artists
//!   and how popular they are, so they rank above uploads that only share a name, and a
//!   famous artist beats a same-named account with three followers.
//! - **Groups**: songs the search names in full come first, then other versions of them
//!   (remixes, covers, live, sped up), then songs that only partly match.
//!
//! Then results are grouped the way Spotify shows them: a top result (an artist or a
//! song), songs, artists and albums.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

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
            // "P!nk", but not "Panic! at"
            '!' if prev_alnum && next_alnum => {
                out.push('i');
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
const STOP: &[&str] = &["the", "a", "an", "of", "and", "by", "to", "in", "on", "feat", "ft", "with", "la", "el", "le", "de"];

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
        let words = folded.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
        Query { text: text.trim().to_string(), squashed: folded.replace(' ', ""), folded, words, typing: true }
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// Whether the search itself mentions `word` (so "nightcore" isn't junk when asked for).
    fn mentions(&self, word: &str) -> bool {
        self.folded.split(' ').any(|w| w == word) || (word.contains(' ') && self.folded.contains(word))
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
        Fields { title: fold(title), artist: fold(artist), album: fold(album), genre: fold(genre) }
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
    let fields: [(&str, f64); 4] = [(&f.title, W_TITLE), (&f.artist, W_ARTIST), (&f.album, W_ALBUM), (&f.genre, W_GENRE)];
    let split: Vec<(Vec<&str>, f64)> = fields.iter().map(|(t, w)| (t.split(' ').filter(|x| !x.is_empty()).collect(), *w)).collect();
    let last = q.words.len() - 1;
    let mut got = 0.0;
    let mut weight = 0.0;
    for (i, qw) in q.words.iter().enumerate() {
        let wt = if STOP.contains(&qw.as_str()) && q.words.len() > 1 { 0.3 } else { 1.0 };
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
    let artist_named = !sa.is_empty() && sq.len() >= 2 && (sa == *sq || (q.typing && sa.starts_with(sq.as_str()) && sq.len() * 2 >= sa.len()));
    Relevance { coverage, whole: whole + tidy, artist_named }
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
    let longform = ["mix", "set", "live", "album", "full", "concert", "hour", "hours", "dj", "podcast", "episode", "sleep"].iter().any(|w| q.mentions(w));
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
    /// The songs of the genres they picked.
    #[serde(skip)]
    pub genres: Vec<Arc<crate::genres::Shelf>>,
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
    Scored { score: s, relevance: r, junk: j }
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

/// The catalog's popularity rank (Deezer's: about 1,000,000 for the biggest hits of the
/// moment, tens of thousands for album tracks nobody plays) on a 0-1 scale.
pub fn catalog_popularity(rank: Option<u64>) -> f64 {
    (rank.unwrap_or(0) as f64 / 1_000_000.0).clamp(0.0, 1.0).sqrt()
}

/// How popular a song is, 0 to 1, comparable across libraries: catalog songs by their
/// rank; library uploads by plays against the most played song from the same library
/// (a library's play counts only mean something next to each other), a little lower,
/// since a big number on a small library is still a small number.
fn popularity_of(t: &WebTrack, most: &HashMap<String, u64>) -> f64 {
    if t.canonical { catalog_popularity(t.plays) } else { 0.8 * popularity(t.plays, most.get(&t.source).copied().unwrap_or(0)) }
}

/// A key that's the same for every copy of a song: title (without "(feat. …)" and
/// such) and the first artist named.
pub fn same_song_key(title: &str, artist: &str) -> String {
    let t = squash(&crate::online::norm(title));
    let first = crate::catalog::primary_artist(artist);
    let first = first.split(" x ").next().unwrap_or(&first);
    format!("{t}|{}", squash(first))
}

/// Which of two copies of the same song to keep: one that plays in full over a preview,
/// the released song over an upload, then downloadable, with a cover, most played.
fn better_copy(a: &WebTrack, b: &WebTrack) -> bool {
    let rank = |t: &WebTrack| (!t.stream.is_empty(), !t.preview, t.canonical, t.downloadable, t.art.is_some(), t.plays.unwrap_or(0), t.duration > 0.0);
    rank(a) > rank(b)
}

/// Two copies with the same title and artist are the same recording unless their lengths
/// say otherwise (a 7-minute live take isn't the 3-minute single), or only one is a remix.
fn same_recording(a: &WebTrack, b: &WebTrack) -> bool {
    let versions = crate::catalog::version_tags;
    (a.duration <= 0.0 || b.duration <= 0.0 || (a.duration - b.duration).abs() <= 30.0) && versions(&a.title) == versions(&b.title)
}

/// Put two copies of one song together. A catalog preview and a free full copy become
/// the free copy wearing the catalog's name, cover and popularity.
pub fn combine(a: WebTrack, b: WebTrack) -> WebTrack {
    let firsts = a.firsts + b.firsts;
    WebTrack { firsts, ..combined(a, b) }
}

fn combined(a: WebTrack, b: WebTrack) -> WebTrack {
    if a.preview && !b.preview && !b.stream.is_empty() {
        return crate::catalog::adopt(&a, b);
    }
    if b.preview && !a.preview && !a.stream.is_empty() {
        return crate::catalog::adopt(&b, a);
    }
    let (mut keep, other) = if better_copy(&b, &a) { (b, a) } else { (a, b) };
    keep.plays = keep.plays.max(other.plays);
    if keep.art.is_none() {
        keep.art = other.art;
    }
    if keep.isrc.is_none() {
        keep.isrc = other.isrc;
    }
    keep
}

/// One copy of each song, in first-seen order.
pub fn one_copy_each(tracks: Vec<WebTrack>) -> Vec<WebTrack> {
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    let mut keep: Vec<Option<WebTrack>> = Vec::with_capacity(tracks.len());
    for t in tracks {
        let key = same_song_key(&t.title, &t.artist);
        let slots = by_key.entry(key).or_default();
        match slots.iter().copied().find(|&i| keep[i].as_ref().is_some_and(|k| same_recording(k, &t))) {
            Some(i) => {
                let k = keep[i].take().unwrap();
                keep[i] = Some(combine(k, t));
            }
            None => {
                slots.push(keep.len());
                keep.push(Some(t));
            }
        }
    }
    keep.into_iter().flatten().collect()
}

/// Whether a song is a different version of something (a remix, a cover, live, sped
/// up…) that the search didn't ask for.
fn modified(q: &Query, title: &str) -> bool {
    crate::catalog::version_tags(title).iter().any(|tag| !q.mentions(tag) && !(tag == &"remix" && q.mentions("mix")))
}

/// Which group a song is listed in, like Spotify: 0, the songs themselves (the released
/// version of anything the search names in full); 1, versions of them (remixes, covers,
/// live takes); 2, everything else that partly matches.
fn group(q: &Query, t: &WebTrack, s: &Scored) -> u8 {
    if s.relevance.coverage < 0.9 {
        2
    } else if modified(q, &t.title) {
        1
    } else {
        0
    }
}

/// Whether what's typed could still become this song (`Some(false)`) or already names it in full
/// (`Some(true)`): its title, its artist, or both.
pub fn so_far(q: &Query, t: &WebTrack) -> Option<bool> {
    if q.squashed.chars().count() < 2 {
        return None;
    }
    let (title, artist) = (fold(&crate::online::norm(&t.title)), fold(&crate::catalog::primary_artist(&t.artist)));
    let names = [format!("{title} {artist}"), format!("{artist} {title}"), title, artist];
    names.iter().any(|n| n.starts_with(&q.folded)).then(|| names.contains(&q.folded))
}

/// How a search leans to the genres somebody picked.
struct Lean<'a> {
    q: &'a Query,
    taste: &'a Taste,
    /// The most plays of a released song, by title: a metal cover of a hit isn't what's meant.
    hits: HashMap<String, u64>,
}

impl<'a> Lean<'a> {
    fn new<'t>(q: &'a Query, taste: &'a Taste, among: impl Iterator<Item = &'t WebTrack>) -> Lean<'a> {
        let mut hits: HashMap<String, u64> = HashMap::new();
        if !taste.genres.is_empty() {
            for t in among.filter(|t| t.canonical) {
                let most = hits.entry(squash(&crate::online::norm(&t.title))).or_default();
                *most = (*most).max(t.plays.unwrap_or(0));
            }
        }
        Lean { q, taste, hits }
    }

    /// 0, a known song or artist typed in full, whatever its genre; 1, one of their genres' that
    /// what's typed could become; 2, the rest.
    fn of(&self, t: &WebTrack) -> u8 {
        if self.taste.genres.is_empty() {
            return 2;
        }
        let Some(full) = so_far(self.q, t) else { return 2 };
        let (mine, plays) = (self.taste.genres.iter().any(|g| g.has(t)), t.plays.unwrap_or(0));
        let most = self.hits.get(&squash(&crate::online::norm(&t.title))).copied().unwrap_or(0);
        if full && (mine || (t.canonical && plays >= 200_000)) {
            0
        } else if mine && !modified(self.q, &t.title) && (most < 500_000 || plays.saturating_mul(2) > most || fold(&crate::catalog::primary_artist(&t.artist)).starts_with(&self.q.folded)) {
            1
        } else {
            2
        }
    }
}

/// Rank songs for a search, best first: one copy of each, grouped (the songs themselves,
/// then other versions of them, then the rest), junk and poor matches dropped (unless
/// that would leave almost nothing).
pub fn rank_tracks(q: &Query, tracks: Vec<WebTrack>, taste: &Taste) -> Vec<(WebTrack, Scored)> {
    if q.is_empty() {
        return tracks.into_iter().map(|t| (t, Scored::default())).collect();
    }
    let tracks = one_copy_each(tracks);
    let mut most: HashMap<String, u64> = HashMap::new();
    for t in tracks.iter().filter(|t| !t.canonical) {
        let m = most.entry(t.source.clone()).or_default();
        *m = (*m).max(t.plays.unwrap_or(0));
    }
    let leans = Lean::new(q, taste, tracks.iter());
    let mut keep: Vec<(WebTrack, Scored)> = tracks
        .into_iter()
        .map(|t| {
            let mut s = score(q, &Candidate::web(&t), popularity_of(&t, &most), taste);
            if t.canonical && !t.stream.is_empty() {
                // the released song, not an upload that shares its name
                s.score += if t.preview { 0.04 } else { 0.1 };
            }
            if t.stream.is_empty() {
                s.score -= 0.15; // known, but nothing to play
            } else if t.preview {
                // prefer full playable tracks over 30s previews
                s.score -= 0.12;
            } else {
                s.score += 0.08; // plays in full
            }
            if leans.of(&t) == 1 {
                s.score += 0.15;
            }
            (t, s)
        })
        .collect();
    let good = keep.iter().filter(|(_, s)| s.relevance.coverage >= MIN_COVERAGE && s.junk < 0.6).count();
    if good >= 5 {
        keep.retain(|(_, s)| s.relevance.coverage >= MIN_COVERAGE && s.junk < 0.6);
    } else {
        keep.retain(|(_, s)| s.relevance.coverage >= 0.3);
    }
    // stable: equal scores keep the libraries' own order
    keep.sort_by(|a, b| group(q, &a.0, &a.1).cmp(&group(q, &b.0, &b.1)).then(b.1.score.total_cmp(&a.1.score)));
    keep.sort_by_cached_key(|(t, _)| leans.of(t));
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
    /// How many times they've been listened to, for artists from Sono's own lists (0
    /// otherwise): says how well known they are, like `followers` does elsewhere.
    #[serde(skip)]
    pub listens: u64,
    #[serde(skip)]
    pub score: f64,
}

// ---------------------------------------------------------------- who was meant

/// How a search names an artist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// Exactly, but for capitals, accents, spaces and punctuation.
    Exact,
    /// A typo or two off ("kayne west").
    Typo,
    /// The first word or words of it, at least half of the name ("kanye").
    Start,
}

/// Other things famous artists get called.
const NICKNAMES: &[(&str, &str)] = &[
    ("1d", "one direction"),
    ("21 pilots", "twenty one pilots"),
    ("bmth", "bring me the horizon"),
    ("chilli peppers", "red hot chili peppers"),
    ("chili peppers", "red hot chili peppers"),
    ("dead mouse", "deadmau5"),
    ("deadmouse", "deadmau5"),
    ("jlo", "jennifer lopez"),
    ("j lo", "jennifer lopez"),
    ("mcr", "my chemical romance"),
    ("mgk", "machine gun kelly"),
    ("nin", "nine inch nails"),
    ("p diddy", "diddy"),
    ("ratm", "rage against the machine"),
    ("rhcp", "red hot chili peppers"),
    ("slim shady", "eminem"),
    ("soad", "system of a down"),
    ("ye", "kanye west"),
];

/// A folded name without what people leave out or write their own way: a leading "the",
/// and "and" / "n" ("Guns N' Roses", "guns and roses").
fn core(folded: &str) -> String {
    let rest = folded.strip_prefix("the ").unwrap_or(folded);
    let words: Vec<&str> = rest.split(' ').collect();
    let last = words.len().saturating_sub(1);
    words.iter().enumerate().filter(|(i, w)| *i == 0 || *i == last || !matches!(**w, "and" | "n")).map(|(_, w)| *w).collect()
}

/// How closely a search names an artist, if it does, and how many letters off it is.
fn nearness(q: &Query, name: &str) -> Option<(Close, usize)> {
    let folded = fold(name);
    let folded = folded.trim();
    if folded.is_empty() || q.squashed.is_empty() {
        return None;
    }
    let (typed, real) = (core(q.folded.trim()), core(folded));
    if folded.replace(' ', "") == q.squashed || typed == real || NICKNAMES.iter().any(|(nick, who)| *nick == q.folded.trim() && *who == folded) {
        return Some((Close::Exact, 0));
    }
    let (ql, nl) = (typed.chars().count(), real.chars().count());
    let start = |name: &str| name.strip_prefix(q.folded.trim()).is_some_and(|rest| rest.starts_with(' '));
    if ql >= 4 && ql * 2 >= nl && (start(folded) || folded.strip_prefix("the ").is_some_and(start)) {
        return Some((Close::Start, 0));
    }
    let typos = match ql {
        0..=3 => 0,
        // only a last letter left off ("adel"): four letters are one away from anything
        4 => usize::from(nl == 5 && real.starts_with(&typed)),
        5..=7 => 1,
        8..=10 => 2,
        _ => 3,
    };
    let off = if typos > 0 { typo_distance(&typed, &real, typos) } else { usize::MAX };
    (off <= typos).then_some((Close::Typo, off))
}

/// How closely a search names an artist, if it does.
pub fn closeness(q: &Query, name: &str) -> Option<Close> {
    nearness(q, name).map(|(how, _)| how)
}

/// How well known a real artist is, about as many as they have fans. An account on a
/// library that isn't in the catalog counts for nothing, whatever it calls itself.
fn renown(a: &ArtistHit) -> u64 {
    if a.verified { a.followers.unwrap_or(0).max(a.listens / 5) } else { 0 }
}

/// The artist a search means, and how it named them. A famous artist named with a typo is
/// meant rather than a little-known one whose name really is spelled that way ("weekend").
pub fn meant<'a>(q: &Query, artists: &'a [ArtistHit]) -> Option<(&'a ArtistHit, Close)> {
    let near: Vec<(&ArtistHit, Close, usize)> = artists.iter().filter_map(|a| nearness(q, &a.name).map(|(how, off)| (a, how, off))).collect();
    // every letter further off takes someone better known
    let best = |want: Close| near.iter().filter(|(_, how, _)| *how == want).max_by_key(|(a, _, off)| renown(a) >> (2 * off)).map(|(a, _, _)| *a);
    let exact = best(Close::Exact);
    // short names are easily one letter from another: only the very famous count then
    let (famous, times) = if q.squashed.chars().count() < 8 { (1_000_000, 100) } else { (25_000, 10) };
    let enough = exact.map_or(0, renown).saturating_mul(times).max(famous);
    if let Some(a) = best(Close::Typo).filter(|a| renown(a) >= enough) {
        return Some((a, Close::Typo));
    }
    // "blink" is blink-182, though there's a small Blink
    if let Some(a) = best(Close::Start).filter(|a| renown(a) >= exact.map_or(0, renown).saturating_mul(100).max(1_000_000)) {
        return Some((a, Close::Start));
    }
    exact.map(|a| (a, Close::Exact))
}

/// Whether the search is more likely after a hit song called exactly that than after this
/// artist ("creep" isn't Creed, "blinding lights" isn't a small band). The better known the
/// artist, the bigger the hit has to be: "weekend" is The Weeknd despite songs called that.
fn hides(q: &Query, tracks: &[WebTrack], a: &ArtistHit, how: Close) -> bool {
    let fame = renown(a);
    let to_the_letter = squash(&a.name) == q.squashed;
    if how == Close::Exact && fame >= if to_the_letter { 250_000 } else { 1_000_000 } {
        return false;
    }
    let bar = 400_000.0 + 130_000.0 * (fame as f64 / 1_000_000.0).max(1.0).log2();
    names_a_hit(q, tracks, bar.min(750_000.0) as u64)
}

/// The artist whose songs a search should bring up besides what was typed: one named with
/// a typo, or without the "The".
pub fn also_ask(q: &Query, artists: &[ArtistHit], tracks: &[WebTrack]) -> Option<String> {
    let (a, how) = meant(q, artists)?;
    (how != Close::Start && renown(a) >= 1000 && fold(&a.name).trim() != q.folded.trim() && !hides(q, tracks, a, how)).then(|| a.name.clone())
}

/// Whether a well-known song is called exactly what was searched for.
fn names_a_hit(q: &Query, tracks: &[WebTrack], rank: u64) -> bool {
    tracks.iter().any(|t| t.canonical && t.plays.unwrap_or(0) >= rank && squash(&t.title) == q.squashed)
}

/// Whether a song is by this artist (not one they're only a guest on).
fn is_by(t: &WebTrack, artist: &str) -> bool {
    let a = squash(artist);
    squash(&t.artist) == a || squash(&crate::catalog::primary_artist(&t.artist)) == a
}

/// An album (or concert, or collection) found by a search.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AlbumHit {
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    /// The songs of it a search found; the album's page gets them all.
    pub tracks: Vec<WebTrack>,
    /// How many songs it has, when that's known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
    /// "album", "ep", "single" or "compile", where that's known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// "deezer:287798"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip)]
    pub score: f64,
}

/// The one result shown big at the top.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[allow(clippy::large_enum_variant)]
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
pub fn group_artists(q: &Query, ranked: &[(WebTrack, Scored)], profiles: &[ArtistHit]) -> Vec<ArtistHit> {
    let mut by: HashMap<String, ArtistHit> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let real: HashSet<String> = profiles.iter().map(|p| squash(&p.name)).collect();
    for (t, s) in ranked {
        if t.artist.trim().is_empty() {
            continue;
        }
        // "Kanye West, Dwele" is one more song by Kanye West, not another artist
        let first = crate::catalog::primary_artist(&t.artist);
        let name = if !real.contains(&squash(&t.artist)) && real.contains(&squash(&first)) { first } else { t.artist.clone() };
        let key = squash(&name);
        let e = by.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            ArtistHit { name, ..Default::default() }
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
                // the same name on a library and in the catalog: one artist, wearing the
                // better-known identity (Kanye West, not a 3-follower "KANYE WEST" account)
                let better = (p.verified, p.followers.unwrap_or(0)) > (e.verified, e.followers.unwrap_or(0));
                e.listens = e.listens.max(p.listens);
                if p.verified && !e.verified {
                    // nothing of a stranger's account stays on the real artist
                    (e.id, e.followers, e.art) = (None, None, None);
                }
                if better || (e.id.is_none() && (p.verified || !e.verified)) {
                    e.id = p.id.clone().or(e.id.take());
                    e.followers = p.followers.or(e.followers);
                    e.verified |= p.verified;
                    if p.verified {
                        e.name = p.name.clone();
                    }
                }
                if p.art.is_some() && (better || (e.art.is_none() && (p.verified || !e.verified))) {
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
            if r.coverage < 0.75 && r.whole < 0.2 && closeness(q, &a.name).is_none() {
                return None;
            }
            let fame = (a.followers.unwrap_or(0).max(renown(&a)) as f64).ln_1p() / 16.0 + (a.plays as f64).ln_1p() / 40.0;
            a.score = r.score() + fame.min(0.4) + (a.songs as f64).min(5.0) * 0.01;
            // an account hardly anyone follows, that only has a word in common
            if !a.verified && a.followers.unwrap_or(0) < 1000 && closeness(q, &a.name) != Some(Close::Exact) {
                a.score -= 0.5;
            }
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
        if a.is_empty() || matches!(a, "Audius" | "Openverse" | "ccMixter" | "Jamendo" | "Internet Archive") {
            continue;
        }
        // (by the main artist: a song with a guest is on the same album)
        let key = format!("{}|{}", squash(a), squash(&crate::catalog::primary_artist(&t.artist)));
        let e = by.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            AlbumHit { title: a.to_string(), artist: t.artist.clone(), ..Default::default() }
        });
        if e.art.is_none() {
            e.art = t.art.clone();
        }
        if t.artist.len() < e.artist.len() {
            e.artist = t.artist.clone();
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
pub fn pick_top(q: &Query, ranked: &[(WebTrack, Scored)], artists: &[ArtistHit], local_best: Option<(&str, f64)>) -> Option<Top> {
    let song = ranked.first();
    let artist = artists.first();
    let songs: Vec<WebTrack> = ranked.iter().take(20).map(|(t, _)| t.clone()).collect();
    // a small band named after a hit doesn't hide it ("blinding lights", "thriller")
    let hit = names_a_hit(q, &songs, 400_000);
    if let Some((a, how)) = meant(q, artists)
        && renown(a) >= 1000
        && !hides(q, &songs, a, how)
    {
        // a well-known artist is the top result even when some song shares the name
        // ("weezer" is Weezer, not a song called "Weezer")
        return Some(Top::Artist(a.clone()));
    }
    if let Some(a) = artist.filter(|a| !hit || renown(a) >= 250_000) {
        let named = relevance(q, &Fields::new("", &a.name, "", ""));
        let exact = squash(&a.name) == q.squashed;
        let song_exact = song.is_some_and(|(t, _)| squash(&t.title) == q.squashed);
        // an exact artist name wins unless a song is called exactly that too and is the
        // better match overall; a half-typed name wins when nothing matches as well
        if (exact && !song_exact) || (named.whole >= 0.25 && song.is_none_or(|(t, s)| squash(&t.artist) == squash(&a.name) || s.relevance.whole < named.whole))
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

/// The song a longer search means although its title says something else, usually because the
/// search is a line of its lyrics ("hello from the other side" is Adele's Hello): two places
/// put it first, or YouTube Music does and no title fits the search. For a whole line its
/// word is always taken: a title that long is an upload named after the line.
fn by_its_words(q: &Query, tracks: &[WebTrack]) -> Option<WebTrack> {
    if q.words.len() < 4 || tracks.iter().all(|t| t.firsts == 0) {
        return None;
    }
    let tracks = one_copy_each(tracks.to_vec());
    if let Some(t) = tracks.iter().find(|t| t.firsts >= 2) {
        return Some(t.clone());
    }
    let covers = |t: &WebTrack| relevance(q, &Fields::new(&t.title, &t.artist, &t.album, "")).coverage;
    if q.words.len() < 5 || (q.words.len() < 8 && tracks.iter().any(|t| covers(t) >= 0.9)) {
        return None;
    }
    tracks.into_iter().find(|t| t.firsts > 0 && t.source == "ytm")
}

/// A hit best known by its remix ("old town road" is Lil Nas X's remix with Billy Ray Cyrus):
/// two places put it first, and but for the version its title is the search.
fn known_by_its_remix(q: &Query, tracks: &[WebTrack]) -> Option<WebTrack> {
    if tracks.iter().all(|t| t.firsts == 0) {
        return None;
    }
    let named = |t: &WebTrack| squash(&crate::online::norm(&t.title)) == q.squashed;
    one_copy_each(tracks.to_vec()).into_iter().find(|t| t.firsts >= 2 && modified(q, &t.title) && named(t))
}

/// The song two places put first, when the best match so far is only an upload that isn't
/// called what was typed ("bilnding ligths" finds an upload with the same typo in its name).
fn agreed(q: &Query, ranked: &[(WebTrack, Scored)]) -> Option<WebTrack> {
    let (best, _) = ranked.first()?;
    if best.canonical || squash(&best.title) == q.squashed {
        return None;
    }
    ranked.iter().find(|(t, s)| t.firsts >= 2 && t.canonical && s.relevance.coverage >= 0.7).map(|(t, _)| t.clone())
}

/// Rank and group everything a search found. `local` are your own songs that matched,
/// already scored (see `score`), best first.
pub fn results(q: &Query, tracks: Vec<WebTrack>, profiles: &[ArtistHit], local: Vec<(String, f64)>, taste: &Taste) -> Results {
    // a famous artist's name with a typo in it, or run together ("kanyewest"): everything's
    // ranked as if it was spelled right
    let fixed = also_ask(q, profiles, &tracks).map(|name| Query { typing: q.typing, ..Query::new(&name) });
    // (unless it's the start of a song in a picked genre, and the artist is little known)
    let unsure = |f: &Query| {
        let leans = Lean::new(q, taste, tracks.iter());
        tracks.iter().any(|t| leans.of(t) == 1) && !profiles.iter().any(|a| squash(&a.name) == f.squashed && renown(a) >= 250_000)
    };
    let fixed = fixed.filter(|f| !unsure(f));
    let q = fixed.as_ref().unwrap_or(q);
    let (lyric, remix) = (by_its_words(q, &tracks), known_by_its_remix(q, &tracks));
    let mut ranked = rank_tracks(q, tracks, taste);
    let artists = group_artists(q, &ranked, profiles);
    let albums = group_albums(q, &ranked);
    let mut top = pick_top(q, &ranked, &artists, local.first().map(|(id, s)| (id.as_str(), *s)));
    // barely the start of an artist's name: a song of a picked genre that starts so goes first
    if let (Some(Top::Artist(a)), Some((t, _))) = (&top, ranked.first())
        && Lean::new(q, taste, ranked.iter().map(|(t, _)| t)).of(t) == 1
        && !taste.genres.iter().any(|g| g.has_artist(&a.name))
        // (or a little-known one whose name is only spelled the same: "no s" isn't N.O.S)
        && (q.squashed.chars().count() * 10 < squash(&a.name).chars().count() * 6 || (renown(a) < 250_000 && fold(&a.name) != q.folded))
    {
        top = Some(Top::Song(t.clone()));
    }
    if let Some(Top::Artist(a)) = &top
        && a.verified
    {
        // their own songs, then everyone else's that share the name
        ranked.sort_by_key(|(t, _)| !(is_by(t, &a.name) && !modified(q, &t.title)));
    }
    let song_on_top = matches!(top, None | Some(Top::Song(_)));
    // (a small band named after the hit doesn't hide it)
    let small = matches!(&top, Some(Top::Artist(a)) if renown(a) < 250_000);
    let sure = lyric.filter(|_| song_on_top).or(remix.filter(|_| song_on_top || small)).or_else(|| agreed(q, &ranked).filter(|_| song_on_top));
    if let Some(t) = sure {
        ranked.retain(|(x, _)| x.id != t.id);
        ranked.insert(0, (t.clone(), Scored::default()));
        top = Some(Top::Song(t));
    }
    let mut tracks: Vec<WebTrack> = ranked.into_iter().map(|(t, _)| t).collect();
    tracks.truncate(80);
    Results { top, tracks, artists, albums, local: local.into_iter().map(|(id, _)| id).collect() }
}

/// How many of the songs already on screen keep their places while slower places answer.
const HELD: usize = 10;

/// `now`, without moving what's already on screen (`before`, from the same search): the songs
/// showing keep their order and the ones that just arrived join below them. Only a clearly
/// better first song goes above. Nothing is held when just uploads were showing, or when the
/// search turns out to mean an artist. Songs of picked genres stay above the rest (see `Lean`).
pub fn settle(q: &Query, taste: &Taste, before: &Results, mut now: Results) -> Results {
    if let Some(Top::Artist(a)) = &now.top
        && !matches!(&before.top, Some(Top::Artist(b)) if squash(&a.name) == squash(&b.name))
    {
        return now;
    }
    if !before.tracks.iter().take(HELD).any(|t| t.canonical) {
        return now;
    }
    let leaning = now.tracks.first().is_some_and(|t| Lean::new(q, taste, now.tracks.iter()).of(t) < 2);
    let mut left = std::mem::take(&mut now.tracks);
    // the first of the songs now ranked above the one on top that's clearly better known
    let better = before.tracks.first().and_then(|old| {
        let fame = |t: &WebTrack| if t.canonical { catalog_popularity(t.plays) } else { 0.0 };
        let above = left.iter().position(|t| same_song(t, old)).unwrap_or(left.len());
        left[..above].iter().position(|new| new.firsts >= 2 || fame(new) > fame(old) + 0.2)
    });
    let mut tracks: Vec<WebTrack> = Vec::with_capacity(left.len());
    if let Some(i) = better {
        tracks.push(left.remove(i));
    }
    for old in before.tracks.iter().take(HELD) {
        if let Some(i) = left.iter().position(|t| same_song(t, old)) {
            tracks.push(left.remove(i));
        }
    }
    tracks.append(&mut left);
    if leaning {
        let leans = Lean::new(q, taste, tracks.iter());
        let places: HashMap<String, u8> = tracks.iter().map(|t| (t.id.clone(), leans.of(t))).collect();
        tracks.sort_by_key(|t| places[&t.id]);
    }
    if let (Some(Top::Song(_)), Some(first)) = (&now.top, tracks.first()) {
        now.top = Some(Top::Song(first.clone()));
    }
    now.tracks = tracks;
    now
}

fn same_song(a: &WebTrack, b: &WebTrack) -> bool {
    a.id == b.id || (same_song_key(&a.title, &a.artist) == same_song_key(&b.title, &b.artist) && same_recording(a, b))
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
        Cache { entries: HashMap::new(), cap: cap.max(1), ttl }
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
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.at).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.entries.remove(&k);
            }
        }
        self.entries.insert(Cache::key(scope, &q.folded), CacheEntry { at: std::time::Instant::now(), folded: q.folded.clone(), tracks, artists });
    }

    /// Songs from the closest recent search: one this search starts with (typing on) or
    /// one that starts with this search (deleting back), the longest such.
    pub fn nearest(&self, scope: &str, q: &Query) -> Option<(Vec<WebTrack>, Vec<ArtistHit>)> {
        let prefix = format!("{scope}\u{1}");
        self.entries
            .iter()
            .filter(|(k, e)| k.starts_with(&prefix) && e.at.elapsed() < self.ttl && e.folded.len() >= 2)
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
        Query { typing: false, ..Query::new(s) }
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
        assert_eq!(typo_distance("teh", "the", 1), 1, "swapped letters are one typo");
        assert_eq!(typo_distance("kitten", "sitting", 3), 3);
        assert_eq!(typo_distance("abc", "xyzxyz", 2), 3, "gives up early");
    }

    #[test]
    fn short_words_need_to_be_spelled_right() {
        assert_eq!(word_match("cat", "car", false), 0.0);
        assert!(word_match("beatles", "beatels", false) > 0.7);
        assert!(word_match("radj", "radiohead", true) > 0.6, "a typo in a word being typed");
        assert_eq!(word_match("radj", "radiohead", false), 0.0);
    }

    #[test]
    fn half_typed_words_count_as_the_start_of_a_word() {
        let q = typed("bohemian rhap");
        let r = relevance(&q, &Fields::new("Bohemian Rhapsody", "Queen", "", ""));
        assert!(r.coverage > 0.95, "{r:?}");
        let q = submitted("bohemian rhap");
        let r2 = relevance(&q, &Fields::new("Bohemian Rhapsody", "Queen", "", ""));
        assert!(r2.coverage < r.coverage, "only the word being typed is a full beginning");
    }

    #[test]
    fn exact_title_beats_a_longer_one() {
        let q = submitted("alive");
        let tracks = vec![wt("1", "Alive and Kicking All Night Long", "Band", Some(100), 200.0), wt("2", "Alive", "Someone", Some(100), 200.0)];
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
        assert_eq!(r[0].0.id, "3", "{:?}", r.iter().map(|(t, s)| (&t.title, &t.artist, s.score)).collect::<Vec<_>>());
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
            tracks.push(wt(&format!("m{i}"), &format!("Midnight City Remix {i}"), "E", Some(10), 240.0));
        }
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1");
        let ids: Vec<&str> = r.iter().map(|(t, _)| t.id.as_str()).collect();
        assert!(!ids.contains(&"4") && !ids.contains(&"5"), "popular but unrelated songs stay out: {ids:?}");
    }

    #[test]
    fn typos_still_find_the_song() {
        let q = submitted("bohemain rapsody");
        let r = rank_tracks(&q, vec![wt("1", "Something Else", "X", None, 200.0), wt("2", "Bohemian Rhapsody", "Queen", None, 300.0)], &Taste::default());
        assert_eq!(r[0].0.id, "2");
    }

    #[test]
    fn junk_sinks_unless_asked_for() {
        let q = submitted("blinding lights");
        let tracks = vec![
            wt("1", "Blinding Lights (Sped Up)", "Fan", Some(5_000_000), 150.0),
            wt("2", "Blinding Lights Type Beat", "Prod", Some(5_000_000), 150.0),
            wt("3", "Blinding Lights", "Singer", Some(1_000), 200.0),
            wt("4", "Blinding Lights snippet", "Singer", Some(1_000), 20.0),
        ];
        let r = rank_tracks(&q, tracks.clone(), &Taste::default());
        assert_eq!(r[0].0.id, "3", "{:?}", r.iter().map(|(t, s)| (&t.title, s.score)).collect::<Vec<_>>());
        let q = submitted("blinding lights sped up");
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1", "asked for it, got it");
    }

    #[test]
    fn a_line_of_the_lyrics_finds_the_song() {
        let first = |t: WebTrack, source: &str| WebTrack { firsts: 1, source: source.into(), ..t };
        let of = |q: &Query, t: Vec<WebTrack>| match results(q, t, &[], Vec::new(), &Taste::default()) {
            Results { top: Some(Top::Song(t)), tracks, .. } => (t.id, tracks.len()),
            r => panic!("{:?}", r.top),
        };
        // two places say so: it beats songs that happen to be called that
        let q = submitted("hello from the other side");
        let other = wt("3", "Hello From The Other Side", "Nobody", Some(10), 200.0);
        let (a, b) = (first(wt("1", "Hello", "Adele", None, 295.0), "deezer"), first(wt("2", "Hello", "Adele", None, 295.0), "ytm"));
        assert_ne!(of(&q, vec![a.clone(), b.clone(), other.clone()]).0, "3");
        // only one does: a title that fits wins
        assert_eq!(of(&q, vec![b, other]).0, "3");
        // nothing fits: YouTube Music's word is taken
        let q = submitted("is this the real life is this just fantasy");
        let queen = first(wt("4", "Bohemian Rhapsody", "Queen", None, 354.0), "ytm");
        assert_eq!(of(&q, vec![wt("5", "This Is the Life", "Amy Macdonald", None, 180.0), queen]).0, "4");
        // a whole line: uploads named after it don't win
        let q = submitted("just a small town girl living in a lonely world");
        let journey = first(wt("8", "Don't Stop Believin'", "Journey", None, 250.0), "ytm");
        assert_eq!(of(&q, vec![wt("9", "Just A Small Town Girl, Living In A Lonely World", "Metal Matt", None, 180.0), journey]).0, "8");
        // a short search is a name, not a lyric
        let q = submitted("rap god slowed");
        let odd = first(wt("6", "Homecoming King", "Montana Of 300", None, 200.0), "ytm");
        assert_eq!(of(&q, vec![odd, wt("7", "Rap God", "Eminem", None, 363.0)]).0, "7");
    }

    #[test]
    fn a_remix_never_takes_the_songs_place() {
        let q = submitted("blinding lights");
        let full = WebTrack { canonical: true, source: "ytm".into(), ..wt("1", "Blinding Lights", "The Weeknd", Some(3_700_000_000), 202.0) };
        let remix = WebTrack { canonical: true, preview: true, source: "itunes".into(), ..wt("2", "Blinding Lights (Remix)", "The Weeknd & ROSALÍA", None, 216.0) };
        let r = rank_tracks(&q, vec![full, wt("3", "Blinding Lights", "Emily Dawn", Some(10), 200.0), remix], &Taste::default());
        assert_eq!((r[0].0.id.as_str(), r[0].0.title.as_str()), ("1", "Blinding Lights"));
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn a_hit_known_by_its_remix_comes_first() {
        let q = submitted("old town road");
        let cover = WebTrack { canonical: true, source: "ytm".into(), ..wt("1", "Old Town Road", "KIDZ BOP Kids", Some(9_000_000), 158.0) };
        let hit = |firsts| WebTrack { canonical: true, source: "ytm".into(), firsts, ..wt("2", "Old Town Road (feat. Billy Ray Cyrus) (Remix)", "Lil Nas X", Some(4_000_000_000), 158.0) };
        let top = |t| results(&q, vec![cover.clone(), t], &[], Vec::new(), &Taste::default()).tracks[0].id.clone();
        assert_eq!(top(hit(2)), "2", "two places put it first");
        assert_eq!(top(hit(1)), "1", "one alone isn't enough");
        // a small band called that doesn't hide it either
        let band = ArtistHit { name: "Old Town Road".into(), verified: true, followers: Some(2_000), ..Default::default() };
        let r = results(&q, vec![hit(2)], &[band], Vec::new(), &Taste::default());
        assert!(matches!(r.top, Some(Top::Song(t)) if t.id == "2"));
        // an upload with the same typo doesn't beat the song two places mean
        let q = submitted("bilnding ligths");
        let upload = wt("3", "Blinding Ligths Remake", "Guilherme", Some(10), 200.0);
        let song = WebTrack { canonical: true, firsts: 2, ..wt("4", "Blinding Lights", "The Weeknd", Some(900_000), 200.0) };
        assert_eq!(results(&q, vec![upload, song], &[], Vec::new(), &Taste::default()).tracks[0].id, "4");
    }

    #[test]
    fn a_half_typed_search_leans_to_picked_genres() {
        let real = |id: &str, title: &str, artist: &str, plays: u64| WebTrack { canonical: true, ..wt(id, title, artist, Some(plays), 200.0) };
        let breath = real("m", "One Last Breath", "Creed", 600_000);
        let lonely = real("p", "One Less Lonely Girl", "Justin Bieber", 900_000);
        let one = real("f", "One", "U2", 800_000);
        let taste = Taste { genres: vec![Arc::new(crate::genres::Shelf::new(vec![breath.clone()]))], ..Taste::default() };
        let order = |q: &Query, taste: &Taste, t: &[&WebTrack]| {
            let r = results(q, t.iter().map(|t| (*t).clone()).collect(), &[], Vec::new(), taste);
            assert!(matches!(&r.top, Some(Top::Song(t)) if t.id == r.tracks[0].id));
            r.tracks.iter().map(|t| t.id.clone()).collect::<String>()
        };
        for q in [typed("one l"), submitted("one l")] {
            assert_eq!(order(&q, &taste, &[&lonely, &breath]), "mp");
            assert_eq!(order(&q, &Taste::default(), &[&lonely, &breath]), "pm", "no genre picked: as before");
        }
        // typed in full, it wins whatever its genre
        assert_eq!(order(&typed("one"), &taste, &[&lonely, &breath, &one]), "fmp");
        assert_eq!(order(&submitted("one less lonely girl"), &taste, &[&lonely, &breath]), "p");
        // a little-known band spelled the same doesn't take its place
        let (scrubs, band) = (real("s", "No Scrubs", "TLC", 800_000), real("n", "Moving Fast", "N.O.S", 300_000));
        let rnb = Taste { genres: vec![Arc::new(crate::genres::Shelf::new(vec![scrubs.clone()]))], ..Taste::default() };
        let nos = ArtistHit { name: "N.O.S".into(), followers: Some(90_000), verified: true, ..Default::default() };
        let r = results(&typed("no s"), vec![band, scrubs], &[nos], Vec::new(), &rnb);
        assert_eq!(r.tracks[0].id, "s");
        assert!(matches!(r.top, Some(Top::Song(_))));
        // a cover by somebody of the genre isn't put above the hit itself
        let (hit, cover) = (real("h", "Blinding Lights", "The Weeknd", 950_000), real("c", "Blinding Lights", "Creed", 90_000));
        let covers = Taste { genres: vec![Arc::new(crate::genres::Shelf::new(vec![cover.clone()]))], ..Taste::default() };
        assert_eq!(order(&typed("blinding li"), &covers, &[&cover, &hit]), "hc");
        // a much bigger song of another genre that answers late doesn't push it down
        let all = |t: &[&WebTrack]| results(&typed("one l"), t.iter().map(|t| (*t).clone()).collect(), &[], Vec::new(), &taste);
        let huge = WebTrack { plays: Some(1_000_000), firsts: 2, ..lonely.clone() };
        let r = settle(&typed("one l"), &taste, &all(&[&breath]), all(&[&huge, &breath]));
        assert_eq!(r.tracks[0].id, "m");
        // and one of the genre that answers late goes above the others
        let r = settle(&typed("one l"), &taste, &all(&[&lonely]), all(&[&lonely, &breath]));
        assert_eq!(r.tracks[0].id, "m");
    }

    #[test]
    fn late_answers_join_below_whats_shown() {
        let settle = |before: &Results, now: Results| super::settle(&typed("x"), &Taste::default(), before, now);
        let real = |id: &str, title: &str, plays: u64| WebTrack { canonical: true, ..wt(id, title, "Someone", Some(plays), 200.0) };
        let shown = |t: Vec<WebTrack>| Results { top: t.first().cloned().map(Top::Song), tracks: t, ..Default::default() };
        let ids = |r: &Results| r.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>().join("");
        let top = |r: &Results| match &r.top { Some(Top::Song(t)) => t.id.clone(), _ => String::new() };
        let (a, b, c, d) = (real("a", "A", 500_000), real("b", "B", 400_000), real("c", "C", 520_000), real("d", "D", 100));
        let before = shown(vec![a.clone(), b.clone()]);
        // c ranks first now, but only just: it doesn't push the list down
        let r = settle(&before, shown(vec![c.clone(), b.clone(), d.clone(), a.clone()]));
        assert_eq!((ids(&r), top(&r)), ("abcd".into(), "a".into()));
        // a far bigger song does come first
        let hit = real("h", "H", 1_000_000_000);
        let r = settle(&before, shown(vec![hit, b.clone(), a.clone()]));
        assert_eq!((ids(&r), top(&r)), ("hab".into(), "h".into()));
        // a full copy that takes a preview's place keeps its spot
        let r = settle(&before, shown(vec![b.clone(), WebTrack { id: "x".into(), ..a.clone() }]));
        assert_eq!(ids(&r), "xb");
        // uploads alone were showing: the released songs replace them
        let r = settle(&shown(vec![wt("u", "U", "Someone", Some(9), 200.0)]), shown(vec![d.clone(), wt("u", "U", "Someone", Some(9), 200.0)]));
        assert_eq!(ids(&r), "du");
        // the search turned out to mean an artist: their songs, in their order
        let artist = Results { top: Some(Top::Artist(ArtistHit { name: "Someone".into(), ..Default::default() })), ..shown(vec![b, a]) };
        assert_eq!(ids(&settle(&before, artist)), "ba");
    }

    #[test]
    fn popularity_breaks_ties_not_matches() {
        let q = submitted("ocean eyes");
        let tracks = vec![wt("1", "Ocean Eyes", "Obscure", Some(5), 200.0), wt("2", "Ocean Eyes", "Famous", Some(5_000_000), 200.0)];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "2");
        let tracks = vec![wt("1", "Ocean Eyes", "Obscure", Some(5), 200.0), wt("2", "Ocean Waves", "Famous", Some(5_000_000), 200.0)];
        let r = rank_tracks(&q, tracks, &Taste::default());
        assert_eq!(r[0].0.id, "1", "a better match beats more plays");
    }

    #[test]
    fn your_plays_count() {
        let q = submitted("rain");
        let tracks = vec![wt("1", "Rain", "Artist A", Some(100), 200.0), wt("2", "Rain", "Artist B", Some(100), 200.0)];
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
        let mut b = wt("archive:x/relay.mp3", "Relay (feat. Someone)", "Mira Vale", None, 200.0);
        b.downloadable = true;
        let r = rank_tracks(&q, vec![a, b], &Taste::default());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0.id, "archive:x/relay.mp3", "the downloadable copy wins");
        assert_eq!(r[0].0.art.as_deref(), Some("https://art"), "and keeps the other's cover");
        assert_eq!(r[0].0.plays, Some(500));
    }

    #[test]
    fn an_artists_name_puts_the_artist_on_top() {
        let q = submitted("kito");
        let tracks =
            vec![wt("1", "Kito Dreams", "Other", Some(10), 200.0), wt("2", "Alive", "Kito", Some(1000), 200.0), wt("3", "Tremble", "Kito", Some(500), 200.0)];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        match r.top {
            Some(Top::Artist(a)) => {
                assert_eq!(a.name, "Kito");
                assert_eq!(a.songs, 2);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(r.artists.len(), 1, "'Other' isn't an artist result for 'kito'");
    }

    #[test]
    fn a_songs_name_puts_the_song_on_top() {
        let q = submitted("tremble");
        let tracks = vec![wt("2", "Alive", "Kito", Some(1000), 200.0), wt("3", "Tremble", "Kito", Some(500), 200.0)];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        assert!(matches!(&r.top, Some(Top::Song(t)) if t.id == "3"), "{:?}", r.top);
        assert!(r.artists.is_empty());
    }

    #[test]
    fn half_typed_artist_on_top() {
        let q = typed("radioh");
        let tracks = vec![wt("1", "Creep", "Radiohead", Some(1000), 200.0), wt("2", "Radio", "Someone", Some(10), 200.0)];
        let r = results(&q, tracks, &[], vec![], &Taste::default());
        assert!(matches!(&r.top, Some(Top::Artist(a)) if a.name == "Radiohead"), "{:?}", r.top);
    }

    #[test]
    fn artist_profiles_bring_pictures_and_pages() {
        let q = submitted("kito");
        let tracks = vec![wt("2", "Alive", "Kito", Some(1000), 200.0)];
        let p = ArtistHit { name: "KITO".into(), art: Some("https://pfp".into()), followers: Some(5000), id: Some("audius:9".into()), ..Default::default() };
        let r = results(&q, tracks, &[p], vec![], &Taste::default());
        let a = &r.artists[0];
        assert_eq!((a.art.as_deref(), a.id.as_deref(), a.songs), (Some("https://pfp"), Some("audius:9"), 1));
    }

    #[test]
    fn your_own_song_can_be_the_top_result() {
        let q = submitted("relay");
        let r = results(&q, vec![wt("1", "Relay", "X", Some(1), 200.0)], &[], vec![("mine".into(), 5.0)], &Taste::default());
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
        let ranked: Vec<(WebTrack, Scored)> = vec![a, b, c].into_iter().map(|t| (t, Scored::default())).collect();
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
        assert!(junk(&submitted("lofi mix"), &Fields::new("Lofi Mix", "A", "", ""), 3600.0) < 0.01, "an hour-long mix is fine when asked for");
        assert!(spammy("🔥🔥🔥 #trap #beat NEW") > 0.1);
    }

    #[test]
    fn same_song_keys() {
        assert_eq!(same_song_key("Relay (feat. Z)", "Mira Vale"), same_song_key("relay", "Mira Vale & Friend"));
        assert_ne!(same_song_key("Relay", "Mira Vale"), same_song_key("Relay", "Other"));
    }

    #[test]
    fn cache_answers_again_and_helps_longer_searches() {
        let mut c = Cache::new(2, std::time::Duration::from_secs(60));
        let radio = vec![wt("1", "Creep", "Radiohead", None, 200.0)];
        c.put("all", &typed("radio"), radio.clone(), vec![]);
        assert_eq!(c.get("all", &typed("Radio")).unwrap().0, radio, "same search, any case");
        assert!(c.get("audius", &typed("radio")).is_none(), "other libraries asked: not the same");
        assert_eq!(c.nearest("all", &typed("radiohe")).unwrap().0, radio, "typing on");
        assert_eq!(c.nearest("all", &typed("rad")).unwrap().0, radio, "deleting back");
        assert!(c.nearest("all", &typed("jazz")).is_none());
        c.put("all", &typed("a1"), vec![], vec![]);
        c.put("all", &typed("a2"), vec![], vec![]);
        assert!(c.get("all", &typed("radio")).is_none(), "oldest goes when full");
        let old = Cache::new(5, std::time::Duration::ZERO);
        assert!(old.get("all", &typed("radio")).is_none());
    }

    #[test]
    fn stop_words_matter_less() {
        let q = submitted("the weeknd");
        let r = rank_tracks(&q, vec![wt("1", "The Hills", "Someone", None, 200.0), wt("2", "Starboy", "The Weeknd", None, 200.0)], &Taste::default());
        assert_eq!(r[0].0.id, "2");
    }

    fn catalog(id: &str, title: &str, artist: &str, rank: u64, duration: f64) -> WebTrack {
        WebTrack {
            id: format!("deezer:{id}"),
            source: "deezer".into(),
            title: title.into(),
            artist: artist.into(),
            duration,
            stream: format!("deezer-preview:{id}"),
            plays: Some(rank),
            preview: true,
            canonical: true,
            ..Default::default()
        }
    }

    fn star(name: &str, fans: u64) -> ArtistHit {
        ArtistHit { name: name.into(), followers: Some(fans), id: Some(format!("deezer:{name}")), verified: true, ..Default::default() }
    }

    fn account(name: &str, followers: u64) -> ArtistHit {
        ArtistHit { name: name.into(), followers: Some(followers), id: Some(format!("audius:{name}")), ..Default::default() }
    }

    #[test]
    fn the_real_artist_beats_a_same_named_account() {
        // what "KANYE WEST" showed before: a 3-follower account on top, remixes for songs
        let q = submitted("KANYE WEST");
        let tracks = vec![
            wt("ia:1", "04 Run This Town (feat. Kanye West &", "Jay-Z", None, 269.0),
            wt("au:1", "Kanye West - Flashing Lights (DROPWIZZ FLIP)", "DROPWIZZ", Some(4000), 236.0),
            wt("au:2", "6IX9INE ft. Nicki Minaj, Kanye West - MAMA (Dujak Remix)", "Dujak", Some(900), 205.0),
            catalog("1", "Stronger", "Kanye West", 880_000, 311.0),
            catalog("2", "Flashing Lights", "Kanye West, Dwele", 850_000, 237.0),
            catalog("3", "Heartless", "Kanye West", 840_000, 211.0),
        ];
        let r = results(&q, tracks, &[account("KANYE WEST", 3), star("Kanye West", 9_800_000)], Vec::new(), &Taste::default());
        match &r.top {
            Some(Top::Artist(a)) => {
                assert_eq!(a.name, "Kanye West");
                assert_eq!(a.followers, Some(9_800_000));
                assert!(a.verified);
            }
            other => panic!("expected the artist, got {other:?}"),
        }
        assert_eq!(r.artists.iter().filter(|a| squash(&a.name) == "kanyewest").count(), 1, "one Kanye");
        let titles: Vec<&str> = r.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles[0], "Stronger", "his best-known song first: {titles:?}");
        let mut own = titles[..3].to_vec();
        own.sort();
        assert_eq!(own, ["Flashing Lights", "Heartless", "Stronger"], "his own songs first: {titles:?}");
        let flip = titles.iter().position(|t| t.contains("FLIP")).unwrap();
        let run = titles.iter().position(|t| t.contains("Run This Town")).unwrap();
        assert!(flip > 2 && run > 2, "features and remixes after his songs: {titles:?}");
    }

    /// Kanye's own songs, a stranger's song named after him, and the stranger.
    fn kanye_songs() -> Vec<WebTrack> {
        vec![
            wt("au:1", "KANYE WEST FREESTYLE", "KANYE WEST", Some(9), 200.0),
            wt("au:2", "Kanye West", "lil random", Some(90_000), 200.0),
            catalog("1", "Stronger", "Kanye West", 880_000, 311.0),
            catalog("2", "Heartless", "Kanye West", 840_000, 211.0),
        ]
    }

    #[test]
    fn however_its_typed_kanye_west_is_kanye_west() {
        for text in ["KANYE WEST", "kanye west", "Kanye  West!", "kanyewest", "kayne west", "kanya west", "kanye wst", "kanye"] {
            let q = submitted(text);
            // someone really is called "Kayne West", with one fan
            let mut who = vec![account("KANYE WEST", 3), star("Kayne West", 1), star("Kanye West", 4_500_000)];
            for lookup in ["answered", "failed"] {
                let r = results(&q, kanye_songs(), &who, Vec::new(), &Taste::default());
                assert!(matches!(&r.top, Some(Top::Artist(a)) if a.name == "Kanye West" && a.verified), "{text}, lookup {lookup}: {:?}", r.top);
                assert!(r.artists.iter().all(|a| a.id.as_deref() != Some("audius:KANYE WEST")), "{text}: not the stranger's page");
                assert_eq!(&r.tracks[..2].iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), &["Stronger", "Heartless"], "{text}, lookup {lookup}");
                // the catalog didn't answer: Sono's own list still knows him
                who = vec![account("KANYE WEST", 3)];
                who.extend(crate::known::like(&q));
            }
        }
    }

    fn top_for(typed: &str, artists: &[ArtistHit], tracks: Vec<WebTrack>) -> String {
        let q = Query { typing: false, ..Query::new(typed) };
        match results(&q, tracks, artists, Vec::new(), &Taste::default()).top {
            Some(Top::Artist(a)) => format!("@{}", a.name),
            Some(Top::Song(t)) => format!("{} by {}", t.title, t.artist),
            _ => String::new(),
        }
    }

    #[test]
    fn weekend_means_the_weeknd() {
        // what Deezer has for "weekend", small bands and songs called that included
        let artists = [star("Weekend", 6566), star("Vampire Weekend", 476_532), star("Weekend Nachos", 47_536), star("The Weeknd", 14_901_916)];
        let songs = || vec![catalog("1", "Weekend", "MEDUZA", 466_441, 180.0), catalog("2", "Starboy", "The Weeknd", 960_000, 230.0)];
        for typed in ["weekend", "the weekend", "weeknd", "Weekend"] {
            assert_eq!(top_for(typed, &artists, songs()), "@The Weeknd", "{typed}");
        }
        // the small ones are still found, by their own names
        assert_eq!(top_for("weekend nachos", &artists, songs()), "@Weekend Nachos");
        assert_eq!(top_for("vampire weekend", &artists, songs()), "@Vampire Weekend");
        let r = results(&Query::new("weekend"), songs(), &artists, Vec::new(), &Taste::default());
        assert!(r.artists.iter().any(|a| a.name == "Weekend"));
        // a barely followed account doesn't get above anyone
        let nobody = ArtistHit { name: "Weekend Warrior Beats".into(), followers: Some(6), ..Default::default() };
        let r = results(&Query::new("weekend"), songs(), &[&artists[..], &[nobody]].concat(), Vec::new(), &Taste::default());
        assert_eq!(r.artists[0].name, "The Weeknd");
        assert_ne!(r.artists[1].name, "Weekend Warrior Beats");
    }

    #[test]
    fn famous_names_the_way_people_type_them() {
        for (typed, name, fans, small) in [
            ("killers", "The Killers", 2_255_227, 0),
            ("the coldplay", "Coldplay", 15_000_000, 0),
            ("beetles", "The Beatles", 8_213_247, 3771),
            ("1975", "The 1975", 610_464, 136),
            ("lord", "Lorde", 3_000_000, 12),
            ("hosier", "Hozier", 1_427_074, 11_775),
            ("lincoln park", "Linkin Park", 12_000_000, 0),
            ("guns and roses", "Guns N' Roses", 8_000_000, 0),
            ("pink", "P!nk", 5_000_000, 0),
            ("21 pilots", "Twenty One Pilots", 5_000_000, 0),
            ("arjit singh", "Arijit Singh", 234_682, 13_214),
            ("blink", "blink-182", 2_348_747, 5707),
        ] {
            assert_eq!(top_for(typed, &[star(typed, small), star(name, fans)], Vec::new()), format!("@{name}"), "{typed}");
        }
        // someone known by that very name stays themselves
        assert_eq!(top_for("creed", &[star("Creed", 1_542_544), star("Creedence", 900_000)], Vec::new()), "@Creed");
        assert_eq!(top_for("banks", &[star("BANKS", 300_000), star("Tanks", 5_000_000)], Vec::new()), "@BANKS");
        assert_eq!(top_for("the the", &[star("The The", 60_000)], Vec::new()), "@The The");
    }

    #[test]
    fn hits_one_letter_from_a_famous_name() {
        let creed = [star("Creed", 1_542_544)];
        assert_eq!(top_for("creep", &creed, vec![catalog("1", "Creep", "Radiohead", 950_000, 238.0)]), "Creep by Radiohead");
        let animals = [star("The Animals", 359_744)];
        assert_eq!(top_for("animals", &animals, vec![catalog("1", "Animals", "Maroon 5", 919_036, 231.0)]), "Animals by Maroon 5");
    }

    #[test]
    fn a_hit_song_isnt_mistaken_for_an_artist() {
        // one letter from Queen, and a famous song's name
        let q = submitted("queens");
        let r = results(&q, vec![catalog("1", "Queens", "Someone", 800_000, 200.0)], &[star("Queen", 12_000_000)], Vec::new(), &Taste::default());
        assert!(matches!(&r.top, Some(Top::Song(t)) if t.title == "Queens"), "{:?}", r.top);
        // a small band named after the hit
        let q = submitted("blinding lights");
        let songs = vec![catalog("1", "Zombie", "Blinding Lights", 300_000, 200.0), catalog("2", "Blinding Lights", "The Weeknd", 950_000, 200.0)];
        let r = results(&q, songs, &[star("Blinding Lights", 1446)], Vec::new(), &Taste::default());
        assert!(matches!(&r.top, Some(Top::Song(t)) if t.artist == "The Weeknd"), "{:?}", r.top);
        // small artists are still found by their own name
        let q = submitted("mira vale");
        let r = results(&q, vec![wt("1", "Relay", "Mira Vale", Some(5), 200.0)], &crate::known::like(&q), Vec::new(), &Taste::default());
        assert!(matches!(&r.top, Some(Top::Artist(a)) if a.name == "Mira Vale"), "{:?}", r.top);
    }

    #[test]
    fn songs_with_guests_count_for_the_artist() {
        let q = submitted("kanye west");
        let r = results(&q, vec![catalog("1", "Flashing Lights", "Kanye West, Dwele", 850_000, 237.0)], &[star("Kanye West", 4_500_000)], Vec::new(), &Taste::default());
        assert_eq!(r.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Kanye West"]);
        assert_eq!(r.artists[0].songs, 1);
    }

    #[test]
    fn weezer() {
        let q = submitted("weezer");
        let tracks = vec![
            wt("au:1", "Buddy Holly (Weezer Cover)", "garage kid", Some(300), 160.0),
            catalog("3", "Island in the Sun", "Weezer", 760_000, 200.0),
            catalog("1", "Buddy Holly", "Weezer", 800_000, 159.0),
            catalog("2", "Say It Ain't So", "Weezer", 780_000, 258.0),
            wt("ia:1", "Weezer Live at the Garage 1994", "weezer fan tapes", None, 3600.0),
        ];
        let r = results(&q, tracks, &[star("Weezer", 2_500_000), account("weezer", 12)], Vec::new(), &Taste::default());
        assert!(matches!(&r.top, Some(Top::Artist(a)) if a.name == "Weezer" && a.verified));
        let titles: Vec<&str> = r.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(&titles[..3], ["Buddy Holly", "Say It Ain't So", "Island in the Sun"], "{titles:?}");
        assert_eq!(titles[3], "Buddy Holly (Weezer Cover)", "covers after the real songs: {titles:?}");
    }

    #[test]
    fn a_free_full_copy_plays_instead_of_the_preview() {
        let q = submitted("across the sea");
        let free = WebTrack { stream: "https://audius/9".into(), ..wt("au:9", "across the sea", "hadashi", Some(12_000), 201.0) };
        let tracks = vec![
            catalog("9", "Across the Sea", "hadashi", 350_000, 200.0),
            wt("au:3", "Across The Sea", "some band", Some(50), 180.0),
            free,
            wt("au:4", "Across the Sea (sped up)", "edits4u", Some(90_000), 150.0),
        ];
        let r = rank_tracks(&q, tracks, &Taste::default());
        let first = &r[0].0;
        assert_eq!(first.id, "au:9", "the free copy plays");
        assert_eq!((first.title.as_str(), first.artist.as_str()), ("Across the Sea", "hadashi"));
        assert!(first.canonical && !first.preview);
        assert_eq!(r.iter().filter(|(t, _)| squash(&t.artist) == "hadashi").count(), 1, "one copy");
        assert_eq!(r.last().unwrap().0.title, "Across the Sea (sped up)", "edits after originals");
    }

    #[test]
    fn a_live_take_stays_separate_from_the_studio_song() {
        let tracks = vec![
            catalog("1", "Nights", "Frank Ocean", 700_000, 307.0),
            WebTrack { stream: "https://x".into(), ..wt("ia:1", "Nights", "Frank Ocean", None, 600.0) },
        ];
        let kept = one_copy_each(tracks);
        assert_eq!(kept.len(), 2);
        assert!(kept[0].preview, "the studio song is still only a preview");
    }

    #[test]
    fn a_song_with_a_guest_is_on_the_same_album() {
        let song = |id: &str, title: &str, artist: &str| {
            let t = WebTrack { id: id.into(), title: title.into(), artist: artist.into(), album: "GNX".into(), canonical: true, ..Default::default() };
            (t, Scored::default())
        };
        let albums = group_albums(&Query::new("kendrick lamar"), &[song("1", "luther", "Kendrick Lamar, SZA"), song("2", "squabble up", "Kendrick Lamar")]);
        assert_eq!(albums.len(), 1);
        assert_eq!((albums[0].artist.as_str(), albums[0].tracks.len()), ("Kendrick Lamar", 2));
    }
}

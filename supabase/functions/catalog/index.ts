// Sono's shared index: one small web service every copy of Sono can ask.
//
// - Who's who: tens of thousands of artists and their best-known songs, from MusicBrainz and
//   ListenBrainz (free to copy). It fills itself: a timer calls /crawl every minute, which
//   fetches the most listened-to artists' songs and finds more artists through theirs.
//   Never audio.
// - Searches: the index works out who was meant (typos, capitals and all), Deezer's free
//   public API is asked for them, and its answer is kept for a day.
// - Albums: Deezer, Apple, MusicBrainz and Discogs are all asked, and their answers put
//   together: one entry per album, and a song list the others can fill gaps in.
// - Whole Spotify playlists (their embed page only shows 100 songs), when Spotify lets
//   this project's Spotify app read them (SPOTIFY_CLIENT_ID / SPOTIFY_CLIENT_SECRET).
// - Taste transfer codes: leave a bundle under a short code, collect it on another device.
//
// Answers use Deezer's own shapes ({ data: [...] }), so the app reads them with the same
// code it uses when it asks Deezer directly. Songs and artists from the index carry an
// `mbid` instead of Deezer's id.
//
// Routes (GET unless said):
//   /search?q=            artists + songs (+ the artist's top songs when q is their name)
//   /search?strict=1&q=   songs only, for Deezer's advanced syntax (artist:"x" track:"y")
//   /search?v=2&q=        the same, with songs from Apple (and MusicBrainz when there are few)
//   /albums?q=            albums, best match first, with how many songs each has
//   /album?title=&artist= one album's songs in order (&deezer=, &track=: ids that are known)
//   /sources              which of the places it asks are answering
//   /artist?id=&limit=    an artist's top songs
//   /isrc?code=           the song with this ISRC
//   /spotify?kind=&id=    a Spotify playlist or album as a list of songs
//   POST /transfer        { ...anything } -> { code }
//   /transfer?code=       -> { payload }
//   POST /crawl           fill the index a little more (only with the timer's key)

import { createClient } from "npm:@supabase/supabase-js@2";

declare const EdgeRuntime: { waitUntil(p: Promise<unknown>): void };

const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
  auth: { persistSession: false },
});

const DEEZER = "https://api.deezer.com";
const DAY = 24 * 60 * 60 * 1000;

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*", "Cache-Control": status === 200 ? "public, max-age=600" : "no-store" },
  });

// ------------------------------------------------------------------ Deezer, trimmed

type DTrack = Record<string, any>;

// only what the app reads: keeps cached answers small
function slimTrack(t: DTrack): DTrack | null {
  if (!t || !t.id || !t.title || t.readable === false) return null;
  return {
    id: t.id,
    title: t.title,
    duration: t.duration ?? 0,
    rank: t.rank ?? 0,
    isrc: t.isrc ?? null,
    link: t.link ?? null,
    preview: t.preview ? "https://www.deezer.com/track/" + t.id : "",
    readable: true,
    artist: { id: t.artist?.id, name: t.artist?.name },
    contributors: Array.isArray(t.contributors) ? t.contributors.map((c: any) => ({ name: c.name })) : undefined,
    album: { id: t.album?.id, title: t.album?.title, cover_xl: t.album?.cover_xl ?? t.album?.cover_big ?? null },
  };
}

function slimArtist(a: DTrack): DTrack | null {
  if (!a || !a.id || !a.name) return null;
  return { id: a.id, name: a.name, nb_fan: a.nb_fan ?? 0, picture_xl: a.picture_xl ?? a.picture_big ?? null };
}

let lastDeezer = 0;
async function deezer(path: string): Promise<any> {
  for (let attempt = 0; attempt < 3; attempt++) {
    const wait = lastDeezer + 110 - Date.now();
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    lastDeezer = Date.now();
    const res = await fetch(DEEZER + path, { headers: { Accept: "application/json" } });
    if (!res.ok) throw new Error(`deezer ${res.status}`);
    const v = await res.json();
    if (v?.error?.code === 4 && attempt < 2) {
      await new Promise((r) => setTimeout(r, 1200));
      continue;
    }
    if (v?.error) throw new Error(`deezer: ${v.error.message}`);
    return v;
  }
  throw new Error("deezer busy");
}

// Deezer now and then answers a search with an empty list when it's busy: ask once more
async function deezerSearch(path: string): Promise<any> {
  const v = await deezer(path);
  return v.data?.length ? v : await deezer(path);
}

// `good`: whether an answer is worth keeping for a day
async function cached(key: string, make: () => Promise<unknown>, good: (payload: any) => boolean = () => true, keep = DAY): Promise<unknown> {
  const { data } = await db.from("lookup_cache").select("payload, created_at").eq("key", key).maybeSingle();
  if (data && Date.now() - new Date(data.created_at).getTime() < keep) return data.payload;
  const payload = await make();
  if (!good(payload)) return payload;
  await db.from("lookup_cache").upsert({ key, payload, created_at: new Date().toISOString() });
  if (Math.random() < 0.02) await db.rpc("sono_tidy");
  return payload;
}

const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");

// ------------------------------------------------------------------ routes

// a song or artist from the index, in Deezer's shape. Listens become Deezer's popularity, on
// a log scale (the most played songs have a million or two). They top out at 650,000, what
// such songs usually have there: any higher and album tracks beat Deezer's real hits
function fromRow(r: any) {
  return {
    id: r.mbid,
    mbid: r.mbid,
    title: r.title,
    duration: r.duration,
    rank: Math.round(Math.min(1, Math.log1p(r.listens) / 14.5) ** 2 * 650_000),
    link: "https://musicbrainz.org/recording/" + r.mbid,
    preview: "",
    readable: true,
    artist: { name: r.artist },
    album: { title: r.album, cover_xl: r.release_mbid ? `https://coverartarchive.org/release/${r.release_mbid}/front-500` : null },
  };
}

const artistRow = (r: any) => ({ id: r.mbid, mbid: r.mbid, name: r.aka ?? r.name, listens: r.listens });

async function indexed(q: string) {
  const [t, a] = await Promise.all([db.rpc("sono_search_tracks", { q, max: 20 }), db.rpc("sono_search_artists", { q, max: 20 })]);
  const artists = (a.data ?? []).map(artistRow);
  let tracks = (t.data ?? []).map(fromRow);
  // an artist's name: their most played songs, not whichever have the shortest titles
  const who = meant(q, artists);
  const id = who && artists.find((x: any) => x.name === who)?.mbid;
  if (id) {
    const top = (await artistTop(id, 20)).data;
    const have = new Set(top.map((x: any) => x.id));
    tracks = [...top, ...tracks.filter((x: any) => !have.has(x.id) && fold(x.artist.name) !== fold(who))];
  }
  return { tracks, artists };
}

// edits to get from one word to another, swapped neighbours counting once
function edits(a: string, b: string): number {
  const d = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array(b.length).fill(0)]);
  for (let j = 1; j <= b.length; j++) d[0][j] = j;
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d[i][j] = Math.min(d[i][j], d[i - 2][j - 2] + 1);
    }
  }
  return d[a.length][b.length];
}

// a name without what people leave out or write their own way: "The", "and", "&"
const core = (s: string) => fold(s.toLowerCase().replace(/^the\s+(?=\S)/, "").replace(/\$/g, "s").replace(/\s(&|and|n'?)\s/g, " "));

// the well-known artist this search names without its "The" or with a typo, if it does
// ("killers", "weekend"). The app decides whether that's who was meant, or a song
function meant(q: string, artists: any[]): string | null {
  const k = core(q);
  const letters = k.length < 5 ? 0 : k.length < 8 ? 1 : k.length < 11 ? 2 : 3;
  const near = artists.filter((a) => core(a.name) === k || (letters && a.listens >= (k.length < 8 ? 1_000_000 : 100_000) && edits(k, core(a.name)) <= letters));
  near.sort((x, y) => y.listens - x.listens);
  return near[0]?.name ?? null;
}

async function search(q: string, strict: boolean, more = false) {
  const key = (strict ? "strict2:" : more ? "all2:" : "find3:") + q.toLowerCase().trim();
  if (strict) {
    return await cached(key, async () => {
      const t = await deezerSearch(`/search/track?q=${encodeURIComponent(q)}&limit=10`);
      return { tracks: { data: (t.data ?? []).map(slimTrack).filter(Boolean) } };
    }, (p) => p.tracks.data.length > 0);
  }
  const known = indexed(q).catch(() => ({ tracks: [], artists: [] }));
  try {
    return await cached(key, async () => {
      const own = await known;
      // both what was typed and who it probably means
      const who = meant(q, own.artists) ?? q;
      const [a, t, w, apple] = await Promise.all([
        deezerSearch(`/search/artist?q=${encodeURIComponent(q)}&limit=6`),
        deezerSearch(`/search/track?q=${encodeURIComponent(q)}&limit=30`),
        fold(who) === fold(q) ? { data: [] } : deezerSearch(`/search/artist?q=${encodeURIComponent(who)}&limit=3`),
        more ? within(1800, appleSongs(q)) : null,
      ]);
      const seen = new Set<number>();
      const artists = [...(w.data ?? []), ...(a.data ?? [])].map(slimArtist).filter((x: any) => x && !seen.has(x.id) && seen.add(x.id));
      let tracks = (t.data ?? []).map(slimTrack).filter(Boolean);
      const named = artists.filter((x: any) => core(x.name) === core(who)).sort((x: any, y: any) => y.nb_fan - x.nb_fan)[0];
      if (named) {
        const top = ((await deezer(`/artist/${named.id}/top?limit=15`)).data ?? []).map(slimTrack).filter(Boolean);
        const have = new Set(top.map((x: any) => x.id));
        tracks = [...top, ...tracks.filter((x: any) => !have.has(x.id))];
      }
      // artists and songs only the index has go after Deezer's
      const names = new Set(artists.map((x: any) => fold(x.name)));
      artists.push(...own.artists.slice(0, 6).filter((x: any) => !names.has(fold(x.name))));
      tracks.push(...own.tracks);
      if (more) {
        const have = new Set(tracks.map((x: any) => songKey(x.title) + "|" + lead(x.artist.name)));
        const add = (list: any[] | null) => {
          for (const x of list ?? []) {
            const k = songKey(x.title) + "|" + lead(x.artist.name);
            if (!have.has(k)) have.add(k), tracks.push(x);
          }
        };
        add(apple);
        if (tracks.length < 8) add(await within(2500, mbSongs(q)));
      }
      return { artists: { data: artists }, tracks: { data: tracks } };
      // (without a single song from Deezer, it was having a bad moment)
    }, (p) => p.tracks.data.some((x: any) => !x.mbid));
  } catch (_) {
    // Deezer unreachable: the index answers alone
    const own = await known;
    if (!own.tracks.length && !own.artists.length) return { error: "nothing found and the catalog is unreachable" };
    return { artists: { data: own.artists }, tracks: { data: own.tracks } };
  }
}

async function artistTop(id: string, limit: number): Promise<any> {
  if (/^[0-9a-f-]{36}$/.test(id)) {
    const { data } = await db.from("catalog_tracks").select("*").eq("artist_mbid", id).order("listens", { ascending: false }).limit(limit);
    return { data: (data ?? []).map(fromRow) };
  }
  return await cached(`artist:${id}:${limit}`, async () => {
    const v = await deezer(`/artist/${encodeURIComponent(id)}/top?limit=${limit}`);
    return { data: (v.data ?? []).map(slimTrack).filter(Boolean) };
  }, (p) => p.data.length > 0);
}

// ------------------------------------------------------------------ the other places

/** What a place says, or null when it takes too long or fails: the others still answer. */
function within<T>(ms: number, p: Promise<T>): Promise<T | null> {
  return Promise.race([p.catch((e) => (console.log(String(e?.message ?? e)), null)), new Promise<null>((r) => setTimeout(() => r(null), ms))]);
}

/** Each place allows only so many questions a minute: past that it's left out for a while. */
const asked: Record<string, number[]> = {};
function room(place: string, aMinute: number) {
  const now = Date.now();
  const recent = (asked[place] ?? []).filter((t) => now - t < 60_000);
  asked[place] = recent;
  if (recent.length >= aMinute) throw new Error(`${place}: enough for this minute`);
  recent.push(now);
}

const APP = "Sono/1 (+https://github.com/Fan-07/sono)";

async function get(place: string, url: string, headers: Record<string, string> = {}): Promise<any> {
  const res = await fetch(url, { headers: { "User-Agent": APP, Accept: "application/json", ...headers }, signal: AbortSignal.timeout(6000) });
  if (!res.ok) throw new Error(`${place} ${res.status}`);
  return await res.json();
}

async function apple(path: string): Promise<any[]> {
  room("apple", 18);
  return (await get("apple", "https://itunes.apple.com" + path)).results ?? [];
}

// MusicBrainz wants a second between questions
let nextMb = 0;
async function mb(path: string): Promise<any> {
  for (let attempt = 0; ; attempt++) {
    const at = Math.max(Date.now(), nextMb);
    if (at - Date.now() > 3000) throw new Error("musicbrainz: too many waiting");
    nextMb = at + 1100;
    await new Promise((r) => setTimeout(r, at - Date.now()));
    try {
      return await get("musicbrainz", "https://musicbrainz.org/ws/2" + path + "&fmt=json");
    } catch (e) {
      // it's often too busy for a moment
      if (attempt >= 2 || !/ 503$/.test(String((e as Error).message))) throw e;
    }
  }
}

const DISCOGS_TOKEN = (Deno.env.get("DISCOGS_TOKEN") ?? "").trim();
async function discogs(path: string): Promise<any> {
  if (!DISCOGS_TOKEN) throw new Error("discogs: no DISCOGS_TOKEN");
  room("discogs", 50);
  return await get("discogs", "https://api.discogs.com" + path, { Authorization: `Discogs token=${DISCOGS_TOKEN}` });
}

const enc = encodeURIComponent;
/** Quoted for MusicBrainz's search. */
const quoted = (s: string) => '"' + s.replace(/[\\"]/g, " ").trim() + '"';
const big = (u?: string) => (u ? u.replace("100x100bb", "600x600bb") : null);

const appleSong = (x: any) => ({
  id: x.trackId,
  src: "itunes",
  title: x.trackName,
  duration: Math.round((x.trackTimeMillis ?? 0) / 1000),
  link: x.trackViewUrl ?? null,
  readable: true,
  artist: { name: x.artistName },
  album: { title: x.collectionName ?? "", cover_xl: big(x.artworkUrl100) },
});
async function appleSongs(q: string) {
  return (await apple(`/search?term=${enc(q)}&entity=song&media=music&limit=25`)).filter((x) => x.kind === "song" && x.trackId && x.trackName).map(appleSong);
}

const credit = (c: any[]) => (c ?? []).map((a) => a.name + (a.joinphrase ?? "")).join("");
const mbCover = (kind: string, id: string) => `https://coverartarchive.org/${kind}/${id}/front-500`;
async function mbSongs(q: string) {
  const v = await mb(`/recording?query=${enc(q)}&limit=15`);
  return (v.recordings ?? []).filter((x: any) => x.score >= 85 && !x.video).map((x: any) => ({
    id: x.id,
    mbid: x.id,
    title: x.title,
    duration: Math.round((x.length ?? 0) / 1000),
    link: "https://musicbrainz.org/recording/" + x.id,
    readable: true,
    artist: { name: credit(x["artist-credit"]) },
    album: { title: x.releases?.[0]?.title ?? "", cover_xl: x.releases?.[0] ? mbCover("release", x.releases[0].id) : null },
  }));
}

// ------------------------------------------------------------------ albums

/** The main artist, for telling whose album it is. */
const lead = (s: string) => core(s.replace(/\s\(\d+\)/g, "").replace(/\*/g, "").split(/,\s|\s(?:feat\.?|ft\.?|featuring)\s/i)[0]);
/** An album's name, without the "- EP" and "- Single" Apple adds, and "(Remastered)". */
const albumName = (s: string) => s.replace(/\s+-\s+(EP|Single)$/i, "").replace(/\s*[([](?:\d{4}\s)?remaster(?:ed)?(?:\s\d{4})?(?:\sversion)?[)\]]/i, "").trim() || s;
const sameAlbum = (a: string, b: string) => fold(albumName(a)) === fold(albumName(b));
/** A song's name, without "(feat. …)", "[Remastered 2009]" and the like. */
const songKey = (s: string) => fold(s.replace(/[([{][^)\]}]*[)\]}]/g, " ").replace(/\s-\s(?:\d{4}\s)?(?:remaster|live|radio edit|single version|mono|stereo).*$/i, "").replace(/\s(?:feat\.|ft\.|featuring)\s.*$/i, "")) || fold(s);

type Album = { title: string; artist: string; count: number; year: number; cover: string | null; deezer?: number; kind?: string; fans: number; from: string[]; order: number };

const year = (d: any) => Number(String(d ?? "").slice(0, 4)) || 0;

async function albumsOnDeezer(q: string, who: string): Promise<Album[]> {
  const [typed, known, people] = await Promise.all([
    deezerSearch(`/search/album?q=${enc(q)}&limit=50`),
    fold(who) === fold(q) ? { data: [] } : deezerSearch(`/search/album?q=${enc(who)}&limit=50`),
    deezerSearch(`/search/artist?q=${enc(who)}&limit=5`),
  ]);
  const them = (people.data ?? []).filter((a: any) => core(a.name) === core(who)).sort((a: any, b: any) => b.nb_fan - a.nb_fan)[0];
  // their albums' own fan counts say which are the famous ones
  const theirs = new Map<number, any>(((them && (await deezer(`/artist/${them.id}/albums?limit=100`)).data) || []).map((a: any) => [a.id, a]));
  const out: Album[] = [];
  const seen = new Set<number>();
  for (const a of [...(known.data ?? []), ...(typed.data ?? [])]) {
    if (!a.id || !a.title || seen.has(a.id)) continue;
    seen.add(a.id);
    const t = theirs.get(a.id);
    out.push({ title: a.title, artist: a.artist?.name ?? "", count: a.nb_tracks ?? 0, year: year(t?.release_date), cover: a.cover_xl ?? a.cover_big ?? null, deezer: a.id, kind: a.record_type, fans: t?.fans ?? 0, from: ["Deezer"], order: out.length });
  }
  return out;
}

async function albumsOnApple(q: string): Promise<Album[]> {
  return (await apple(`/search?term=${enc(q)}&entity=album&media=music&limit=40`)).filter((x) => x.collectionName).map((x, i) => ({
    title: albumName(x.collectionName), artist: x.artistName ?? "", count: x.trackCount ?? 0, year: year(x.releaseDate), cover: big(x.artworkUrl100), kind: / - Single$/.test(x.collectionName) ? "single" : "album", fans: 0, from: ["Apple Music"], order: i,
  }));
}

async function albumsOnMusicBrainz(q: string, who: string): Promise<Album[]> {
  const v = await mb(`/release-group?query=${enc(`(releasegroup:${quoted(q)} OR artist:${quoted(who)}) AND (primarytype:album OR primarytype:ep)`)}&limit=50`);
  return (v["release-groups"] ?? []).filter((g: any) => !g["secondary-types"]?.length).map((g: any, i: number) => ({
    title: g.title, artist: credit(g["artist-credit"]), count: 0, year: year(g["first-release-date"]), cover: mbCover("release-group", g.id), kind: "album", fans: 0, from: ["MusicBrainz"], order: i,
  }));
}

async function albumsOnDiscogs(q: string): Promise<Album[]> {
  const v = await discogs(`/database/search?type=master&q=${enc(q)}&per_page=30`);
  return (v.results ?? []).filter((x: any) => x.title?.includes(" - ") && !(x.format ?? []).includes("Single")).map((x: any, i: number) => {
    const at = x.title.indexOf(" - ");
    return { title: x.title.slice(at + 3), artist: x.title.slice(0, at).replace(/\s\(\d+\)/g, "").replace(/\*/g, ""), count: 0, year: year(x.year), cover: null, kind: "album", fans: (x.community?.have ?? 0), from: ["Discogs"], order: i };
  });
}

async function albums(q: string) {
  return await cached("albums3:" + q.toLowerCase().trim(), async () => {
    const own = (await db.rpc("sono_search_artists", { q, max: 20 })).data?.map(artistRow) ?? [];
    const famous = meant(q, own);
    const who = famous ?? q;
    const lists = await Promise.all([
      within(5000, albumsOnDeezer(q, who)),
      within(2500, albumsOnApple(who === q ? q : who)),
      within(2500, albumsOnMusicBrainz(q, who)),
      within(2500, albumsOnDiscogs(q)),
    ]);
    // one entry per album. The first place that has it gives the details; the others fill in
    const by = new Map<string, Album>();
    for (const a of lists.flatMap((l) => l ?? [])) {
      const k = fold(albumName(a.title)) + "|" + lead(a.artist);
      const e = by.get(k);
      if (!e) {
        by.set(k, a);
      } else if (e.from[0] !== a.from[0]) {
        e.year ||= a.year;
        e.cover ??= a.cover;
        e.count ||= a.count;
        e.fans = Math.max(e.fans, a.fans);
        if (!e.from.includes(a.from[0])) e.from.push(a.from[0]);
      }
    }
    // how much each artist is listened to, for telling Weezer's Pinkerton from a stranger's
    const names = [...new Set([...by.values()].map((a) => sonoFold(a.artist.split(/,\s/)[0])))].filter(Boolean).slice(0, 80);
    const known = new Map<string, number>();
    for (const r of (await db.from("catalog_artists").select("name_key, aka_key, listens").in("name_key", names)).data ?? []) known.set(r.name_key, Math.max(known.get(r.name_key) ?? 0, r.listens));
    const words = sonoFold(q).split(" ").filter(Boolean);
    const [want, them] = [core(q), core(who)];
    const scored = [...by.values()].map((a) => {
      const [title, artist] = [core(albumName(a.title)), lead(a.artist)];
      const text = " " + sonoFold(a.title + " " + a.artist) + " ";
      const hit = title === want ? 3 : artist === them ? (!famous ? 1.5 : them === want ? 3 : 2) : words.every((w) => text.includes(" " + w)) ? (title.startsWith(want) ? 1.5 : 1) : 0;
      const fame = Math.log10(1 + (known.get(sonoFold(a.artist.split(/,\s/)[0])) ?? 0)) / 3 + (famous ? Math.log10(1 + a.fans) / (them === want ? 1 : 3) : 0);
      const small = a.kind === "single" || a.count === 1 ? 2 : 0;
      return { a, hit, score: hit + fame - small + a.from.length * 0.1 - a.order * 0.003 };
    });
    // only listed somewhere without a song count: worth showing when it's plainly what was asked
    const fits = scored.filter((x) => x.hit > 0 && (x.a.count > 0 || x.a.from.length > 1));
    const best = (fits.length ? fits : scored.filter((x) => x.a.deezer).slice(0, 10)).sort((x, y) => y.score - x.score).slice(0, 40);
    return { data: best.map(({ a }) => ({ title: a.title, artist: a.artist, count: a.count, year: a.year || null, cover: a.cover, deezer: a.deezer ?? null, from: a.from })) };
  }, (p) => p.data.length > 0, SIX_HOURS);
}

/** Discogs asks that nothing of theirs is kept for longer. */
const SIX_HOURS = 6 * 60 * 60 * 1000;
/** Like the database's sono_fold: words stay apart. */
const sonoFold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();

type List = { from: string; link: string | null; cover: string | null; songs: any[] };

async function listOnDeezer(title: string, artist: string, id: string, track: string): Promise<List | null> {
  if (!id && track) {
    const t = await deezer(`/track/${enc(track)}`).catch(() => null);
    if (t && sameAlbum(t.album?.title ?? "", title)) id = String(t.album.id);
  }
  if (!id) {
    const v = await deezerSearch(`/search/album?q=${enc(`${artist.split(/,\s/)[0]} ${title}`)}&limit=25`);
    id = String((v.data ?? []).find((a: any) => sameAlbum(a.title, title) && lead(a.artist?.name ?? "") === lead(artist))?.id ?? "");
  }
  if (!id) return null;
  const [about, songs] = await Promise.all([deezer(`/album/${enc(id)}`), deezer(`/album/${enc(id)}/tracks?limit=500`)]);
  // (songs not played in this country are on the album all the same)
  return { from: "Deezer", link: about.link ?? null, cover: about.cover_xl ?? null, songs: (songs.data ?? []).map((t: any) => slimTrack({ ...t, readable: true, album: about })).filter(Boolean) };
}

async function listOnApple(title: string, artist: string): Promise<List | null> {
  const found = await apple(`/search?term=${enc(`${artist.split(/,\s/)[0]} ${title}`)}&entity=album&media=music&limit=15`);
  const a = found.find((x) => sameAlbum(x.collectionName ?? "", title) && lead(x.artistName ?? "") === lead(artist));
  if (!a) return null;
  const songs = (await apple(`/lookup?id=${a.collectionId}&entity=song&limit=200`)).filter((x) => x.kind === "song").map(appleSong);
  return { from: "Apple Music", link: a.collectionViewUrl ?? null, cover: big(a.artworkUrl100), songs };
}

async function listOnMusicBrainz(title: string, artist: string): Promise<List | null> {
  const v = await mb(`/release?query=${enc(`release:${quoted(albumName(title))} AND artist:${quoted(artist.split(/,\s/)[0])} AND status:official`)}&limit=50`);
  const same = (v.releases ?? []).filter((x: any) => sameAlbum(x.title, title) && lead(credit(x["artist-credit"])) === lead(artist) && x["track-count"]);
  if (!same.length) return null;
  // the edition with the usual number of songs
  const often = new Map<number, number>();
  for (const x of same) often.set(x["track-count"], (often.get(x["track-count"]) ?? 0) + 1);
  const usual = [...often].sort((a, b) => b[1] - a[1])[0][0];
  const it = await mb(`/release/${same.find((x: any) => x["track-count"] === usual).id}?inc=recordings+artist-credits`);
  const cover = mbCover("release", it.id);
  const songs = (it.media ?? []).flatMap((m: any) => m.tracks ?? []).filter((t: any) => t.recording).map((t: any) => ({
    id: t.recording.id, mbid: t.recording.id, title: t.title, duration: Math.round((t.length ?? t.recording.length ?? 0) / 1000), link: "https://musicbrainz.org/recording/" + t.recording.id, readable: true,
    artist: { name: credit(t["artist-credit"] ?? it["artist-credit"]) }, album: { title, cover_xl: cover },
  }));
  return { from: "MusicBrainz", link: "https://musicbrainz.org/release/" + it.id, cover, songs };
}

async function listOnDiscogs(title: string, artist: string): Promise<List | null> {
  const by = artist.split(/,\s/)[0];
  const v = await discogs(`/database/search?type=master&release_title=${enc(albumName(title))}&artist=${enc(by)}&per_page=10`);
  const hit = (v.results ?? []).find((x: any) => sameAlbum(x.title.slice(x.title.indexOf(" - ") + 3), title));
  if (!hit) return null;
  const m = await discogs(`/masters/${hit.id}`);
  const all = (m.tracklist ?? []).flatMap((t: any) => (t.type_ === "index" && t.sub_tracks?.length ? t.sub_tracks : [t])).filter((t: any) => t.title && t.type_ !== "heading");
  const secs = (d: string) => (d ? d.split(":").reduce((n, x) => n * 60 + (Number(x) || 0), 0) : 0);
  const songs = all.map((t: any, i: number) => ({
    id: `${hit.id}-${i + 1}`, src: "discogs", title: t.title, duration: secs(t.duration), link: m.uri ?? null, readable: true,
    artist: { name: t.artists?.length ? t.artists.map((a: any) => a.name.replace(/\s\(\d+\)$/, "")).join(", ") : by }, album: { title, cover_xl: null },
  }));
  return { from: "Discogs", link: m.uri ?? null, cover: null, songs };
}

/** One list out of several: the first is the album, and a song it lacks goes in where it
 *  belongs when at least two of the others have it. */
function putTogether(lists: List[]): any[] {
  const [first, ...rest] = lists;
  const out = [...first.songs];
  const have = new Set(out.map((s) => songKey(s.title)));
  for (const l of rest) {
    let after = -1;
    for (const s of l.songs) {
      const k = songKey(s.title);
      const at = out.findIndex((o) => songKey(o.title) === k);
      if (at >= 0) {
        after = at;
        out[at].duration ||= s.duration;
      } else if (!have.has(k) && rest.filter((r) => r.songs.some((x) => songKey(x.title) === k)).length >= 2) {
        out.splice(++after, 0, s);
        have.add(k);
      }
    }
  }
  const cover = lists.map((l) => l.cover).find(Boolean) ?? null;
  return out.map((s) => ({ ...s, album: { ...s.album, cover_xl: s.album?.cover_xl ?? cover } }));
}

async function album(title: string, artist: string, id: string, track: string) {
  return await cached(`album2:${id || fold(title) + "|" + lead(artist)}`, async () => {
    const lists = (await Promise.all([
      within(5000, listOnDeezer(title, artist, id, track)),
      within(3500, listOnApple(title, artist)),
      within(5000, listOnMusicBrainz(title, artist)),
      within(3500, listOnDiscogs(title, artist)),
    ])).filter((l): l is List => !!l?.songs.length);
    if (!lists.length) return { error: "no place lists this album", data: [] };
    return { data: putTogether(lists), from: lists.map((l) => ({ name: l.from, link: l.link, count: l.songs.length })) };
  }, (p) => p.data.length > 0, SIX_HOURS);
}

async function sources() {
  const ask: [string, () => Promise<any>][] = [
    ["deezer", () => deezer("/album/287798")],
    ["apple", () => apple("/search?term=weezer&entity=album&limit=1")],
    ["musicbrainz", () => mb("/release-group?query=pinkerton&limit=1")],
    ["discogs", () => discogs("/database/search?q=pinkerton&type=master&per_page=1")],
  ];
  const said = await Promise.all(ask.map(async ([name, f]) => [name, await f().then(() => "ok", (e) => String(e?.message ?? e))]));
  return Object.fromEntries(said);
}

async function byIsrc(code: string) {
  return await cached(`isrc:${code.toUpperCase()}`, async () => slimTrack(await deezer(`/track/isrc:${encodeURIComponent(code)}`)) ?? { error: "not found" });
}

// ------------------------------------------------------------------ filling the index

const LB = "https://api.listenbrainz.org/1";
const SIMILAR = "https://labs.api.listenbrainz.org/similar-artists/json?algorithm=session_based_days_7500_session_300_contribution_5_threshold_10_limit_100_filter_True_skip_30&artist_mbids=";
const UA = { "User-Agent": "Sono index (+https://github.com/Fan-07/sono)", Accept: "application/json" };
/** Their song lists need a (free) account's token: listenbrainz.org/settings. */
const TOKEN = Deno.env.get("LISTENBRAINZ_TOKEN") ?? "";
/** They ask for one call a second at most, and a run starts every minute. */
const BATCH = 46;
/** Enough of both: then only artists fetched over a month ago are fetched again. */
const WANT_ARTISTS = 20_000, WANT_SONGS = 800_000;
/** Artists fewer people than this listen to aren't worth the room. */
const MIN_LISTENS = 1000;

let nextLb = 0;
async function lb(url: string, init: RequestInit = {}): Promise<any> {
  for (let attempt = 0; attempt < 3; attempt++) {
    const at = Math.max(Date.now(), nextLb);
    nextLb = at + 1000;
    await new Promise((r) => setTimeout(r, at - Date.now()));
    const res = await fetch(url, { ...init, headers: { ...UA, Authorization: `Token ${TOKEN}`, ...(init.headers ?? {}) }, signal: AbortSignal.timeout(20_000) });
    if (res.status === 429) {
      await new Promise((r) => setTimeout(r, (Number(res.headers.get("x-ratelimit-reset-in")) || 5) * 1000 + 200));
      continue;
    }
    // close to the limit: wait for the next window instead of hitting it
    if (Number(res.headers.get("x-ratelimit-remaining") ?? 9) < 3) await new Promise((r) => setTimeout(r, (Number(res.headers.get("x-ratelimit-reset-in")) || 5) * 1000));
    if (!res.ok) throw new Error(`listenbrainz ${res.status}`);
    return await res.json();
  }
  throw new Error("listenbrainz busy");
}

/** Add these artists (id to name) with how much they're listened to. */
async function addArtists(names: Map<string, string>): Promise<number> {
  const ids = [...names.keys()];
  let added = 0;
  for (let i = 0; i < ids.length; i += 500) {
    const counts: any[] = await lb(`${LB}/popularity/artist`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ artist_mbids: ids.slice(i, i + 500) }) });
    const rows = counts.filter((c) => (c.total_listen_count ?? 0) >= MIN_LISTENS && names.get(c.artist_mbid)).map((c) => ({ mbid: c.artist_mbid, name: names.get(c.artist_mbid)!, listens: c.total_listen_count }));
    if (rows.length) await db.from("catalog_artists").upsert(rows, { onConflict: "mbid", ignoreDuplicates: true });
    added += rows.length;
  }
  return added;
}

// the first artists: the most played of all time and lately
async function seed() {
  const names = new Map<string, string>();
  for (const range of ["all_time", "year", "month"]) {
    const v = await lb(`${LB}/stats/sitewide/artists?range=${range}&count=1000`);
    for (const a of v.payload?.artists ?? []) if (a.artist_mbid && a.artist_name && !a.artist_name.startsWith("[")) names.set(a.artist_mbid, a.artist_name);
  }
  await addArtists(names);
}

/** How many of an artist's songs to keep: more for the ones people search for most. */
const songsFor = (listens: number) => (listens > 2_000_000 ? 120 : listens > 500_000 ? 60 : listens > 100_000 ? 32 : 18);

async function crawlOne(a: any, found: Map<string, string> | null): Promise<number> {
  const recs: any[] = await lb(`${LB}/popularity/top-recordings-for-artist/${a.mbid}`);
  const credits = new Map<string, number>();
  const seen = new Set<string>();
  const songs: any[] = [];
  for (const r of recs) {
    if (!r.recording_mbid || !r.recording_name) continue;
    if (r.artists?.[0]?.artist_mbid === a.mbid) {
      const n = r.artists[0].artist_credit_name;
      credits.set(n, (credits.get(n) ?? 0) + (r.total_listen_count ?? 0));
    }
    const k = fold(r.recording_name);
    if (songs.length >= songsFor(a.listens) || seen.has(k)) continue;
    seen.add(k);
    songs.push({
      mbid: r.recording_mbid,
      title: r.recording_name,
      artist: r.artist_name,
      artist_mbid: a.mbid,
      album: r.release_name ?? null,
      release_mbid: r.caa_release_mbid ?? null,
      duration: Math.round((r.length ?? 0) / 1000),
      listens: r.total_listen_count ?? 0,
    });
  }
  if (songs.length) {
    const { error } = await db.from("catalog_tracks").upsert(songs, { onConflict: "mbid" });
    if (error) throw new Error(error.message);
  }
  const aka = [...credits.entries()].sort((x, y) => y[1] - x[1])[0]?.[0];
  await db.from("catalog_artists").update({ aka: aka && fold(aka) !== fold(a.name) ? aka : null, crawled_at: new Date().toISOString() }).eq("mbid", a.mbid);
  if (found) for (const s of await lb(SIMILAR + a.mbid).catch(() => [])) if (s.artist_mbid && s.name) found.set(s.artist_mbid, s.name);
  return songs.length;
}

async function crawl() {
  if (!TOKEN) return console.log("no LISTENBRAINZ_TOKEN yet, nothing fetched");
  const { count } = await db.from("catalog_artists").select("mbid", { count: "exact", head: true });
  if (!count) await seed();
  const { count: done } = await db.from("catalog_artists").select("mbid", { count: "exact", head: true }).not("crawled_at", "is", null);
  const { count: songs } = await db.from("catalog_tracks").select("mbid", { count: "estimated", head: true });
  if ((done ?? 0) >= WANT_ARTISTS && (songs ?? 0) >= WANT_SONGS) {
    await db.from("crawl_settings").update({ want_artists: done }).eq("only_row", true).gt("want_artists", done);
  }
  // looking for more artists takes a second call each: only when few are left to do
  const grow = (count ?? 0) - (done ?? 0) < 500;
  const { data: batch } = await db.rpc("sono_claim", { n: grow ? BATCH / 2 : BATCH });
  const todo = [...(batch ?? [])].sort((x: any, y: any) => y.listens - x.listens);
  const found = new Map<string, string>();
  const stop = Date.now() + 48_000;
  let ok = 0, failed = 0, kept = 0;
  await Promise.all([0, 1, 2, 3].map(async () => {
    for (let a = todo.shift(); a && Date.now() < stop; a = todo.shift()) {
      try {
        const n = await crawlOne(a, grow ? found : null);
        kept += n;
        ok++;
      } catch (e) {
        failed++;
        console.log("crawl", a.name, String((e as Error).message ?? e));
        // turned away: stop asking until the next run
        if (/ 40[13]$/.test(String((e as Error).message))) todo.length = 0;
      }
    }
  }));
  // artists like those that aren't in the index yet, if enough people listen to them
  const ids = [...found.keys()];
  const fresh: string[] = [];
  for (let i = 0; i < ids.length; i += 150) {
    const { data } = await db.from("catalog_artists").select("mbid").in("mbid", ids.slice(i, i + 150));
    const have = new Set((data ?? []).map((r: any) => r.mbid));
    fresh.push(...ids.slice(i, i + 150).filter((x) => !have.has(x)));
  }
  const added = await addArtists(new Map(fresh.map((id) => [id, found.get(id)!]))).catch(() => 0);
  console.log(`crawled ${ok}, failed ${failed}, kept ${kept} songs, found ${added} new artists`);
}

// ------------------------------------------------------------------ Spotify playlists

let spotifyToken: { value: string; until: number } | null = null;

async function spotifyAuth(): Promise<string> {
  if (spotifyToken && spotifyToken.until > Date.now() + 60_000) return spotifyToken.value;
  const id = Deno.env.get("SPOTIFY_CLIENT_ID"), secret = Deno.env.get("SPOTIFY_CLIENT_SECRET");
  if (!id || !secret) throw new Error("no Spotify app set up");
  const res = await fetch("https://accounts.spotify.com/api/token", {
    method: "POST",
    headers: { Authorization: "Basic " + btoa(`${id}:${secret}`), "Content-Type": "application/x-www-form-urlencoded" },
    body: "grant_type=client_credentials",
  });
  if (!res.ok) throw new Error(`spotify token ${res.status}`);
  const v = await res.json();
  spotifyToken = { value: v.access_token, until: Date.now() + (v.expires_in ?? 3600) * 1000 };
  return spotifyToken.value;
}

async function spotifyGet(url: string) {
  const res = await fetch(url, { headers: { Authorization: `Bearer ${await spotifyAuth()}` } });
  if (!res.ok) throw new Error(`spotify ${res.status}`);
  return await res.json();
}

const song = (t: any, albumName?: string) =>
  t && t.name
    ? {
      title: t.name,
      artist: (t.artists ?? []).map((a: any) => a.name).join(", "),
      album: t.album?.name ?? albumName ?? "",
      duration: (t.duration_ms ?? 0) / 1000,
      isrc: t.external_ids?.isrc ?? null,
    }
    : null;

async function spotifyList(kind: string, id: string) {
  if (!/^[A-Za-z0-9]{10,40}$/.test(id)) return { error: "bad id" };
  return await cached(`spotify:${kind}:${id}`, async () => {
    const base = "https://api.spotify.com/v1";
    if (kind === "album") {
      const a = await spotifyGet(`${base}/albums/${id}`);
      const songs = (a.tracks?.items ?? []).map((t: any) => song(t, a.name)).filter(Boolean);
      let next = a.tracks?.next;
      while (next && songs.length < 2000) {
        const p = await spotifyGet(next);
        songs.push(...(p.items ?? []).map((t: any) => song(t, a.name)).filter(Boolean));
        next = p.next;
      }
      return { name: a.name, picture: a.images?.[0]?.url ?? null, songs };
    }
    const p = await spotifyGet(`${base}/playlists/${id}?fields=name,images`);
    const songs: any[] = [];
    // /items is the current name; /tracks the older one
    let next: string | null = `${base}/playlists/${id}/items?limit=100`;
    let first = true;
    while (next && songs.length < 10000) {
      let page;
      try {
        page = await spotifyGet(next);
      } catch (e) {
        if (!first) throw e;
        page = await spotifyGet(`${base}/playlists/${id}/tracks?limit=100`);
      }
      first = false;
      for (const it of page.items ?? []) {
        const s = song(it.item ?? it.track);
        if (s) songs.push(s);
      }
      next = page.next;
    }
    return { name: p.name, picture: p.images?.[0]?.url ?? null, songs };
  });
}

// ------------------------------------------------------------------ transfer codes

const ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no 0/O, 1/I

function newCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(8));
  const c = Array.from(bytes, (b) => ALPHABET[b % ALPHABET.length]).join("");
  return c.slice(0, 4) + "-" + c.slice(4);
}

async function transferPut(req: Request) {
  const text = await req.text();
  if (text.length > 4 * 1024 * 1024) return json({ error: "too big" }, 413);
  let payload;
  try {
    payload = JSON.parse(text);
  } catch {
    return json({ error: "not JSON" }, 400);
  }
  for (let i = 0; i < 5; i++) {
    const code = newCode();
    const { error } = await db.from("transfers").insert({ code: code.replace("-", ""), payload });
    if (!error) {
      if (Math.random() < 0.1) await db.rpc("sono_tidy");
      return json({ code });
    }
  }
  return json({ error: "couldn't make a code" }, 500);
}

async function transferGet(code: string) {
  const c = code.toUpperCase().replace(/[^A-Z0-9]/g, "");
  const { data } = await db.from("transfers").select("payload, expires_at").eq("code", c).maybeSingle();
  if (!data || new Date(data.expires_at).getTime() < Date.now()) return json({ error: "no transfer has that code (they last a week)" }, 404);
  return new Response(JSON.stringify({ payload: data.payload }), { headers: { "Content-Type": "application/json", "Cache-Control": "no-store" } });
}

// ------------------------------------------------------------------ serve

Deno.serve(async (req) => {
  const url = new URL(req.url);
  const route = url.pathname.replace(/^\/(functions\/v1\/)?catalog/, "") || "/";
  const p = url.searchParams;
  try {
    if (route === "/transfer") return req.method === "POST" ? await transferPut(req) : await transferGet(p.get("code") ?? "");
    if (route === "/crawl" && req.method === "POST") {
      const { data } = await db.from("crawl_settings").select("key").single();
      if (!data?.key || req.headers.get("x-sono-key") !== data.key) return json({ error: "no" }, 403);
      // answer at once and carry on in the background: the timer doesn't wait
      EdgeRuntime.waitUntil(crawl().catch((e) => console.log("crawl failed", String(e?.message ?? e))));
      return json({ ok: true });
    }
    if (req.method !== "GET") return json({ error: "GET only" }, 405);
    switch (route) {
      case "/search": {
        const q = (p.get("q") ?? "").trim().slice(0, 200);
        if (!q) return json({ artists: { data: [] }, tracks: { data: [] } });
        return json(await search(q, p.get("strict") === "1", p.get("v") === "2"));
      }
      case "/albums": {
        const q = (p.get("q") ?? "").trim().slice(0, 200);
        return json(q ? await albums(q) : { data: [] });
      }
      case "/album": {
        const [title, artist] = [p.get("title") ?? "", p.get("artist") ?? ""].map((x) => x.trim().slice(0, 300));
        const [id, track] = [p.get("deezer") ?? "", p.get("track") ?? ""].map((x) => x.replace(/\D/g, ""));
        if (!title || !artist) return json({ error: "title and artist, please" }, 400);
        return json(await album(title, artist, id, track));
      }
      case "/sources":
        return json(await sources());
      case "/artist":
        return json(await artistTop(p.get("id") ?? "", Math.min(100, Number(p.get("limit") ?? 50) || 50)));
      case "/isrc":
        return json(await byIsrc(p.get("code") ?? ""));
      case "/spotify":
        return json(await spotifyList(p.get("kind") === "album" ? "album" : "playlist", p.get("id") ?? ""));
      case "/health":
        return json({ ok: true });
    }
    return json({ error: "no such route" }, 404);
  } catch (e) {
    // 200 with an error: the app falls back to asking Deezer itself, and doesn't take
    // one failed lookup to mean the whole index is down
    return json({ error: String((e as Error).message ?? e) });
  }
});

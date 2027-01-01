// What Discover's start page works out by itself: the quick picks at the top, which moods a
// search is about, and the one list of songs and albums for a search that means an artist.
import { squashName, type AlbumHit, type Blend, type Home, type Played, type Playlist, type QItem, type Source, type Station, type Release, type WebTrack } from "./webapi";
import type { Album } from "./api";
import { artistNames } from "./artists";
import { LIKED } from "./liked";
import { GENRES } from "./genres";
import { MOODS, type Mood } from "./moods";

const lead = (line: string) => artistNames(line)[0]?.name ?? "";

/** Something you keep coming back to. */
export type QuickPick =
  | { kind: "artist"; key: string; name: string; plays: number }
  | { kind: "album"; key: string; name: string; plays: number; artist: string; cover: string; /** it's in your library */ album?: Album }
  | { kind: "playlist"; key: string; name: string; plays: number; playlist: Playlist };

/** The albums and artists you play most and your playlists, up to `most`. Every kind gets a
 *  few places, so one artist you love doesn't fill them all. */
export function quickPicks(played: Played[], playlists: Playlist[], albums: Album[], most = 8): QuickPick[] {
  const artists = new Map<string, QuickPick & { kind: "artist" }>();
  const records = new Map<string, QuickPick & { kind: "album" } & { songs: number }>();
  const times = new Map<string, number>();
  const yours = new Map(albums.map((a) => [a.id, a]));
  for (const { item, plays } of played) {
    times.set(item.id, plays).set(item.path, plays);
    const name = lead(item.artist);
    const who = squashName(name);
    if (!who || who.startsWith("unknown") || item.id.startsWith("radio:")) continue;
    const a = artists.get(who);
    if (a) a.plays += plays;
    else artists.set(who, { kind: "artist", key: "artist:" + who, name, plays });
    const mine = yours.get(item.album_id);
    if (!mine && !item.album.trim()) continue;
    const key = mine ? "album:" + mine.id : `album:${squashName(item.album)}|${who}`;
    const r = records.get(key);
    if (r) (r.plays += plays), r.songs++;
    else records.set(key, { kind: "album", key, name: mine?.title ?? item.album, plays, artist: mine?.artist ?? name, cover: item.album_id, album: mine, songs: 1 });
  }
  const by = (a: QuickPick, b: QuickPick) => b.plays - a.plays;
  const lists = playlists.filter((p) => p.items.length)
    .map((p): QuickPick => ({ kind: "playlist", key: "playlist:" + p.id, name: p.name, playlist: p, plays: p.items.reduce((n, i) => n + (times.get(i.local ?? i.web?.id ?? "") ?? 0), 0) }))
    // (Liked songs comes first)
    .sort((a, b) => +(b.key === "playlist:" + LIKED) - +(a.key === "playlist:" + LIKED) || by(a, b) || (b as { playlist: Playlist }).playlist.created - (a as { playlist: Playlist }).playlist.created);
  // (one song of an album is the song you like, not the album)
  const kinds: QuickPick[][] = [lists, [...records.values()].filter((r) => r.songs > 1).map(({ songs: _, ...r }) => r).sort(by), [...artists.values()].sort(by)];
  const out: QuickPick[] = [];
  for (let i = 0; out.length < most && kinds.some((k) => i < k.length); i++) for (const k of kinds) if (k[i] && out.length < most) out.push(k[i]);
  return out;
}

const plain = (s: string) => s.toLowerCase().replace(/&/g, "and").replace(/[^\p{L}\p{N}]+/gu, "");
/** Every mood, and the genres no mood is named after already. */
const KINDS: Mood[] = [
  ...MOODS,
  ...GENRES.filter((g) => !MOODS.some((m) => plain(m.name) === plain(g.name))).map((g, i) => ({ name: g.name, words: [g.word], hue: (i * 47 + 12) % 360 })),
];

/** The moods and genres a search could be about: "rock", "punj", "90s rock". */
export function moodsFor(query: string): Mood[] {
  const q = plain(query);
  if (q.length < 3) return [];
  const words = query.split(/\s+/).map(plain);
  return KINDS.filter((m) => {
    const n = plain(m.name);
    return n.startsWith(q) || words.includes(n) || (q.length >= 4 && m.words.some((w) => plain(w).startsWith(q)));
  }).slice(0, 6);
}

export type Row = { kind: "song"; song: WebTrack; /** its place among the songs */ at: number } | { kind: "album"; album: AlbumHit };

/** An artist's songs and albums in one list: two songs, then an album, and so on. `tracks` keep
 *  their order; only albums by the artist themself count. */
export function together(artist: string, tracks: WebTrack[], albums: AlbumHit[], songs = 6, records = 3): Row[] {
  const who = squashName(artist);
  const s: Row[] = tracks.slice(0, songs).map((song, at) => ({ kind: "song", song, at }));
  const a: Row[] = albums.filter((x) => squashName(lead(x.artist)) === who).slice(0, records).map((album) => ({ kind: "album", album }));
  const out: Row[] = [];
  while (s.length || a.length) out.push(...s.splice(0, 2), ...a.splice(0, 1));
  return out;
}

/** "Single, 21 Aug": what it is and when it came out. */
export function cameOut(r: Release, locale?: string): string {
  const kind = r.kind === "ep" ? "EP" : r.kind === "single" ? "Single" : "Album";
  const d = new Date(r.date + "T00:00:00Z");
  return isNaN(+d) ? kind : `${kind}, ${d.toLocaleDateString(locale, { day: "numeric", month: "short", timeZone: "UTC" })}`;
}

/** "With The Killers, Blur and Foo Fighters" */
export function company(names: string[]): string {
  return names.length ? "With " + listed(names) : "";
}
const listed = (names: string[]) => (names.length < 2 ? names.join("") : names.slice(0, -1).join(", ") + " and " + names[names.length - 1]);

/** Who's on a station: "Weezer, with The Killers and Blur" when it starts from a song. */
export function onIt(s: Station): string {
  const others = company(s.with.map((a) => a.name));
  return s.song ? `${s.artist.name}, w${others.slice(1)}` : others;
}

/** Who's in a mix: "Weezer, Blur, Cake and more" */
export const among = (b: Blend) => b.artists.length > 3 ? b.artists.slice(0, 3).map((a) => a.name).join(", ") + " and more" : listed(b.artists.map((a) => a.name));

/** The name over your mixes. */
export const madeFor = (name: string) => `Made for ${name || "you"}`;

/** An album with a song of yours on it, and the songs of it that are known already. */
export type Liked = AlbumHit & { cover: string; /** it's in your library */ own?: Album };

/** Albums that songs you like are on: the ones with a heart, newest first, then the online
 *  ones you've played more than once. Not singles, and none that `picks` has already. */
export function likedAlbums(played: Played[], playlists: Playlist[], albums: Album[], picks: QuickPick[] = [], most = 20): Liked[] {
  const out = new Map<string, Liked>();
  const nameOf = (title: string, artist: string) => squashName(title) + "|" + squashName(lead(artist));
  const own = new Map(albums.map((a) => [nameOf(a.title, a.artist), a]));
  const had = new Set(picks.flatMap((p) => (p.kind === "album" ? [nameOf(p.name, p.artist)] : [])));
  const add = (song: string, title: string, artist: string, web: WebTrack | null, cover: string | null) => {
    const key = nameOf(title, artist);
    const mine = own.get(key);
    if (!title.trim() || !lead(artist) || had.has(key) || (!mine && !web) || squashName(title.replace(/\s+-\s+single$/i, "")) === squashName(song)) return;
    const a = out.get(key);
    if (!a) out.set(key, { title: mine?.title ?? title, artist: mine?.artist ?? lead(artist), art: web?.art ?? null, tracks: web ? [web] : [], cover: mine?.id ?? cover ?? "web:" + web!.id, own: mine });
    else if (web && !a.tracks.some((t) => t.id === web.id)) a.tracks.push(web);
  };
  for (const i of playlists.find((p) => p.id === LIKED)?.items ?? []) add(i.title, i.album, i.artist, i.web, null);
  for (const { item: i } of played.filter((p) => p.plays > 1 && p.item.album_id.startsWith("web:") && !p.item.id.startsWith("radio:")).sort((a, b) => b.plays - a.plays)) add(i.title, i.album, i.artist, asSong(i), i.album_id);
  return [...out.values()].slice(0, most);
}

/** Whether there's anything on it at all. */
export const bare = (h: Home | null) => !h || !(h.stations.length || h.releases.length || h.mixes.length);

/** A song you've played online, back as a library song (like `as_web` in history.rs). */
export function asSong(q: QItem): WebTrack {
  const source = q.id.split(":")[0] as Source;
  return { id: q.id, source, title: q.title, artist: q.artist, album: q.album, duration: q.duration, art: q.art ?? null, stream: q.url ?? "", downloadable: false,
    license: null, page: null, genre: null, preview: !q.url || q.url.startsWith("deezer-preview:") || source === "itunes", canonical: ["deezer", "itunes", "musicbrainz", "discogs"].includes(source) };
}

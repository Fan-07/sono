// The public library and playlists: typed wrappers around app/src-tauri/src/web.rs.
import { invoke } from "@tauri-apps/api/core";
import type { LibraryView, Status } from "./api";

export type Source = "tidal" | "saavn" | "ytm" | "youtube" | "audius" | "archive" | "jamendo" | "openverse" | "ccmixter" | "radio" | "deezer" | "itunes" | "musicbrainz" | "discogs";
export type WebTrack = {
  id: string; source: Source; title: string; artist: string; album: string; duration: number;
  art: string | null; stream: string; downloadable: boolean; license: string | null; page: string | null; genre: string | null; plays?: number | null;
  /** The recording's ISRC, when known. */
  isrc?: string | null;
  /** Metadata-only catalog entry (no full copy resolved yet; 30-second previews are disabled). */
  preview?: boolean;
  /** The released song itself (from the catalog, or a free copy matched to it). */
  canonical?: boolean;
  /** Your own copy of the song (a library song id): it plays that file in full, not the preview. */
  mine?: string | null;
  /** Honest audio quality/format label (e.g. "FLAC", "320 kbps"). */
  quality?: string | null;
  /** True only after a full-copy lookup actually ran and found nothing. */
  missing?: boolean;
};
export type Found = { tracks: WebTrack[]; failed: string[] };
export type Sources = { tidal: boolean; saavn: boolean; ytm: boolean; audius: boolean; archive: boolean; jamendo: boolean; openverse: boolean; ccmixter: boolean };
export type Keys = { jamendo: string | null; tidal_url?: string | null };
export type PItem = { title: string; artist: string; album: string; duration: number; local: string | null; web: WebTrack | null; sure?: number | null;
  /** It wasn't found, but this other release of it (longer or shorter) was. */
  maybe?: WebTrack | null;
  /** That was offered, and the answer was no. */
  declined?: boolean;
};
export type Playlist = {
  id: string; name: string; icon: string; picture: string | null; description: string;
  items: PItem[]; source: string | null; created: number;
  /** Something to know about how it was imported. */
  note?: string | null;
  /** Pictures it had before, the latest first. */
  pictures?: string[];
  /** Songs left out of the import because they were in it already. */
  repeats?: number;
  /** Downloaded: every online song in it is kept in full, so it plays with no internet. */
  offline?: boolean;
};
/** What a playlist's download button says and does. `have` of `all` songs are on this device
 *  (the ones that can't be downloaded aren't counted). */
export type DownloadState = { kind: "none" | "some" | "all" | "running"; have: number; all: number };
export function downloadState(p: Pick<OfflineProgress, "done" | "total" | "none" | "local" | "running"> | undefined): DownloadState {
  if (!p) return { kind: "none", have: 0, all: 0 };
  const have = p.done + p.local;
  const all = Math.max(have, p.total - p.none + p.local);
  const kind = p.running ? "running" : have >= all && all > 0 ? "all" : have ? "some" : "none";
  return { kind, have, all };
}

/** How far a playlist's download has got (see web.rs OfflineProgress). */
export type OfflineProgress = { id: string; done: number; total: number; failed: number; none: number; local: number; running: boolean };
/** A "Download all" on many songs (see web.rs Batch): saved to your music folder, kept inside
 *  Sono (streaming-only), no free copy anywhere, or failed just now. */
export type Batch = { job: string; total: number; done: number; saved: number; kept: number; none: number; failed: number; running: boolean };
export type DownloadsView = { songs: string[]; albums: string[]; playlists: string[]; music_dir: string };
/** found: songs that play (in full or as a preview); full: in full. */
export type ImportProgress = { id: string; running: boolean; done: number; total: number; found: number; full: number };
/** What a taste transfer code brought in. */
export type Received = { playlists: number; searches: number; played: number };

/** An artist a search found: `id` ("audius:…") when they have a page on a library. */
export type ArtistHit = { name: string; art: string | null; songs: number; plays: number; followers: number | null; id: string | null; verified?: boolean };
/** `tracks` are the ones the search found; `count` is how many the album has, when known. */
export type AlbumHit = { title: string; artist: string; art: string | null; tracks: WebTrack[]; count?: number; year?: number; /** where that's known */ kind?: "album" | "ep" | "single" | "compile"; id?: string };
/** All of an album's songs, and who listed them: [name, page]. */
export type AlbumSongs = { tracks: WebTrack[]; from: [string, string | null][] };
/** A public playlist a search found. */
export type PlaylistHit = { id: string; title: string; by: string; art: string | null };
/** A song in one, by name only: saving the playlist is what looks its songs up. */
export type ListedSong = { title: string; artist: string; duration: number };
/** `mixes`: long videos. They have no audio of their own, so they stay out of the queue
 *  (`web.watch` opens one). */
export type Extras = { playlists: PlaylistHit[]; mixes: WebTrack[] };
/** Things to leave on: free mixes that play like any song, and radio stations. */
export type Lasting = { mixes: WebTrack[]; stations: WebTrack[] };
/** Endless songs around a song or an artist; they're asked for when it's opened. */
export type Station = { song: string | null; artist: ArtistHit; with: ArtistHit[] };
/** A record that came out lately: `date` "2026-08-21", `kind` "album", "ep" or "single". */
export type Release = AlbumHit & { date: string; kind: string };
/** A public playlist whose songs all play in Sono. */
export type Mix = { id: string; title: string; art: string | null };
/** A few of your artists who go together, in one mix: "Mix 1". */
export type Blend = { number: number; artists: ArtistHit[] };
/** What Discover starts with. `old`: kept from before, worth asking for again. */
export type Home = { blends?: Blend[]; stations: Station[]; releases: Release[]; mixes: Mix[]; old?: boolean };
/** Live radio: it has no length, and there's nothing to jump in or save. */
export const isRadio = (t: { id: string } | null | undefined) => !!t?.id.startsWith("radio:");
/** The big result at the top: an artist, an online song, or one of your own songs (library id). */
export type Top = ({ kind: "artist" } & ArtistHit) | ({ kind: "song" } & WebTrack) | { kind: "local"; id: string };
export type SearchResults = { top: Top | null; tracks: WebTrack[]; artists: ArtistHit[]; albums: AlbumHit[]; local: string[] };
/** One step of a search as you type (see web_search_live in web.rs). */
export type SearchUpdate = {
  seq: number; query: string; results: SearchResults; pending: string[]; failed: string[];
  done: boolean; offline: boolean; provisional: boolean;
  /** Every song was looked for: no more of them will turn out to be unplayable. */
  checked: boolean;
};
/** A recent search: words typed, or a song / artist / song of yours picked from results. */
export type SearchEntry = { kind: "query" | "song" | "artist" | "local"; text: string; track?: WebTrack | null; artist?: ArtistHit | null; local?: string | null; at?: number };
/** A song you've played (a queue entry), how often, and when last (seconds since 1970). */
export type Played = { item: QItem; plays: number; last: number };
export type QItem = { id: string; path: string; title: string; artist: string; album: string; album_id: string; duration: number; url?: string | null; art?: string | null };

export const sourceNames: Record<Source, string> = { tidal: "TIDAL Lossless", saavn: "JioSaavn", ytm: "YouTube Music", youtube: "YouTube", audius: "Audius", archive: "Internet Archive", jamendo: "Jamendo", openverse: "Openverse", ccmixter: "ccMixter", radio: "Live radio", deezer: "Catalog", itunes: "Catalog", musicbrainz: "Catalog", discogs: "Catalog" };

export const webapi = {
  search: (query: string, sources?: Sources) => invoke<Found>("web_search", { query, sources }),
  /** Songs for these words. `mix`: other music goes in between. */
  suggest: (taste: string[], mix = false) => invoke<Found>("web_suggest", { taste, mix }),
  keysGet: () => invoke<Keys>("web_keys_get"),
  keysSet: (keys: Keys) => invoke<void>("web_keys_set", { keys }),
  open: (url: string) => invoke<void>("web_open", { url }),
  play: (tracks: WebTrack[], start: number, whole = false) => invoke<Status>("web_play", { tracks, start, whole }),
  queue: (tracks: WebTrack[], next: boolean) => invoke<Status>("web_queue", { tracks, next }),
  download: (track: WebTrack) => invoke<{ path: string; existed: boolean }>("web_download", { track }),
  /** Fetch a song into the cache for Cipher (no download to the library); its path comes back. */
  cipherFetch: (track: WebTrack, hide: boolean) => invoke<string>("web_cipher_fetch", { track, hide }),
  /** Which of these online songs play with no internet (downloaded, or in the cache), by id. */
  offlineReady: (tracks: WebTrack[]) => invoke<string[]>("web_offline_ready", { tracks }),
  /** Answers arrive as "sono://search" events (SearchUpdate), newest `seq` wins. */
  /** `genres`: the words of their taste; songs of the genres among them come first. */
  searchLive: (seq: number, query: string, sources: Sources | undefined, typing: boolean, genres: string[]) => invoke<void>("web_search_live", { seq, query, sources, typing, genres }),
  artist: (name: string, id: string | null) => invoke<WebTrack[]>("web_artist", { name, id }),
  /** An artist's albums, EPs and singles, newest first. */
  artistAlbums: (name: string, id: string | null) => invoke<AlbumHit[]>("web_artist_albums", { name, id }),
  /** All of an artist's songs: `have` first, then the rest on those records. */
  artistSongs: (name: string, id: string | null, have: WebTrack[], albums: AlbumHit[]) => invoke<WebTrack[]>("web_artist_songs", { name, id, have, albums }),
  /** All of an album's songs, in its order (a search only finds some of them). Quick: what
   *  one place has, at once, instead of what they all make of it. */
  album: (al: AlbumHit, quick = false) => invoke<AlbumSongs>("web_album", { title: al.title, artist: al.artist, id: al.id ?? null, tracks: al.tracks, quick }),
  /** Albums for a search, best match first, with how many songs each has. */
  albums: (query: string) => invoke<AlbumHit[]>("web_albums", { query }),
  /** What someone still typing probably means to search for. */
  complete: (input: string, taste: string[], genresOnly = false) => invoke<string[]>("web_complete", { input, taste, genresOnly }),
  /** Get the songs of the genres picked ready for searches. */
  genresReady: (taste: string[]) => invoke<void>("web_genres_ready", { taste }),
  /** Playlists for a search, and long mixes when it asks for something long. */
  extras: (query: string) => invoke<Extras>("web_extras", { query }),
  /** Free long mixes (`always`: even if the words don't ask for something long) and radio
   *  stations. No words: the most listened-to stations. */
  lasting: (query: string, always = false) => invoke<Lasting>("web_lasting", { query, always }),
  /** Where YouTube's player can sit, if not in the window itself. */
  youtubePage: () => invoke<string | null>("youtube_page"),
  listed: (id: string) => invoke<ListedSong[]>("web_playlist", { id }),
  /** Artists to start from: the ones you play most, then what everyone's playing. */
  topArtists: () => invoke<ArtistHit[]>("web_top_artists"),
  /** Stations, new records and playlists for what you play. What's kept from last time comes
   *  at once (empty the first time); `fresh` asks for all of it again. */
  home: (taste: string[], fresh: boolean) => invoke<Home>("web_home", { taste, fresh }),
  /** A station for an artist, and playlists they're on. */
  featuring: (name: string, id: string | null) => invoke<Home>("web_featuring", { name, id }),
  /** A station's songs, different ones each time. */
  station: (s: Station) => invoke<WebTrack[]>("web_station", { song: s.song, artist: s.artist.name, id: s.artist.id }),
  blend: (b: Blend) => invoke<WebTrack[]>("web_blend", { artists: b.artists }),
  mix: (id: string) => invoke<WebTrack[]>("web_mix", { id }),
  history: () => invoke<SearchEntry[]>("search_history"),
  historyAdd: (entry: SearchEntry) => invoke<SearchEntry[]>("search_history_add", { entry }),
  historyRemove: (entry: SearchEntry) => invoke<SearchEntry[]>("search_history_remove", { entry }),
  historyClear: () => invoke<SearchEntry[]>("search_history_clear"),
  recent: () => invoke<Played[]>("recent_get"),
  recentForget: (id: string | null) => invoke<Played[]>("recent_forget", { id }),
  recentPlay: (ids: string[], start: number) => invoke<Status>("recent_play", { ids, start }),
  playlists: () => invoke<Playlist[]>("playlists_get"),
  save: (playlist: Playlist) => invoke<Playlist[]>("playlist_save", { playlist }),
  remove: (id: string) => invoke<Playlist[]>("playlist_delete", { id }),
  /** Put songs in Liked songs (the newest first), or take them out. */
  like: (songs: PItem[], on: boolean) => invoke<Playlist[]>("songs_like", { songs, on }),
  add: (id: string, localIds: string[], tracks: WebTrack[]) => invoke<Playlist[]>("playlist_add", { id, localIds, tracks }),
  playPlaylist: (id: string, start: number, whole = false) => invoke<Status>("playlist_play", { id, start, whole }),
  import: (input: string) => invoke<Playlist[]>("playlist_import", { input }),
  /** Whether to use the other release found for a missing song (`PItem.maybe`). */
  answer: (id: string, title: string, artist: string, yes: boolean) => invoke<Playlist[]>("playlist_answer", { id, title, artist, yes }),
  rematch: (id: string) => invoke<Playlist[]>("playlist_rematch", { id }),
  /** Leave playlists and history under a short code for another device. */
  transferSend: () => invoke<string>("transfer_send"),
  transferReceive: (code: string) => invoke<Received>("transfer_receive", { code }),
  /** Download a whole playlist (runs in the background; "sono://offline" events say how far). */
  /** `resume`: carrying on by itself, so songs that were deleted stay deleted. */
  downloadPlaylist: (id: string, resume = false) => invoke<Playlist[]>("playlist_download", { id, resume }),
  queuePlaylist: (id: string, places: number[], next: boolean) => invoke<Status>("playlist_queue", { id, places, next }),
  undownloadPlaylist: (id: string) => invoke<Playlist[]>("playlist_undownload", { id }),
  playlistCount: (id: string) => invoke<OfflineProgress>("playlist_count", { id }),
  offlineProgress: () => invoke<OfflineProgress[]>("playlists_offline"),
  /** "Save for offline" on a streaming-only song (kept inside the app). */
  keep: (track: WebTrack) => invoke<void>("web_keep", { track }),
  unkeep: (id: string) => invoke<void>("web_unkeep", { id }),
  kept: () => invoke<string[]>("web_kept"),
  /** Whether an online song is on this device for good (downloaded, kept, or yours already). */
  have: (track: WebTrack) => invoke<boolean>("web_have", { track }),
  /** The same for many songs: the ids of the ones that are here. */
  /** The files of each of these songs that Sono saved itself. */
  copies: (tracks: WebTrack[]) => invoke<string[][]>("web_copies", { tracks }),
  deleteSongs: (paths: string[]) => invoke<{ library: LibraryView; playlists: Playlist[]; kept: string[]; failed: string[] }>("songs_delete", { paths }),
  ownMusic: () => invoke<string>("own_music_dir"),
  playlistSongs: (id: string) => invoke<PItem[] | null>("playlist_songs", { id }),
  haveThese: (tracks: WebTrack[]) => invoke<string[]>("web_have_these", { tracks }),
  downloads: () => invoke<DownloadsView>("web_downloads"),
  /** Download many songs in the background; "sono://downloads" events (Batch) say how it goes. */
  downloadAll: (tracks: WebTrack[]) => invoke<string>("web_download_all", { tracks }),
};

/** The line shown when a big download ends: "120 downloaded, 380 have no free copy". */
export function downloadSummary(b: { saved: number; kept: number; none: number; failed: number }): string {
  const got = b.saved + b.kept;
  const parts = [`${got} downloaded`];
  if (b.none) parts.push(`${b.none} ${b.none === 1 ? "has" : "have"} no free copy`);
  if (b.failed) parts.push(`${b.failed} couldn't download right now (tried again next time)`);
  if (!got && !b.failed && b.none) return b.none === 1 ? "No free library has this song in full" : `None of these ${b.none} songs have a free copy`;
  return parts.join(", ");
}

/** A playlist entry's state: plays from a file, plays in full from the web, plays a
 * 30-second preview, or nothing to play. */
export function itemKind(i: PItem): "local" | "web" | "preview" | "missing" {
  if (i.local) return "local";
  if (!i.web || !i.web.stream) return "missing";
  return i.web.preview ? "preview" : "web";
}

/** The songs there's a question about: not found, but another release of them was. */
export function asking(items: PItem[]): PItem[] {
  return items.filter((i) => i.maybe && !i.local && itemKind(i) !== "web");
}

/** What the button that looks for missing songs says: the first look is over once any was found. */
export function lookLabel(items: PItem[]): string {
  return items.some((i) => itemKind(i) === "web" || itemKind(i) === "local") ? "Search again" : "Find full songs";
}

/** The pictures to pick from when editing a playlist: the ones it has had, without the one it
 * shows now. */
export function otherPictures(now: string | null, had: (string | null | undefined)[]): string[] {
  return [...new Set(had)].filter((p): p is string => !!p && p !== now);
}

/** "1.2M fans" for catalog artists, "340 followers" for library accounts. */
export function fame(a: ArtistHit, short: (n: number) => string): string {
  if (!a.followers) return a.songs ? `${a.songs} songs` : "Artist";
  return `${short(a.followers)} ${a.verified ? "fans" : "followers"}`;
}

/** How an import went, in words: "542 songs: 120 play in full, 380 as previews, 42 not found". */
export function importSummary(items: PItem[]): string {
  let full = 0, preview = 0, missing = 0;
  for (const i of items) {
    const k = itemKind(i);
    if (k === "missing") missing++;
    else if (k === "preview") preview++;
    else full++;
  }
  const parts = [`${full} play in full`];
  if (preview) parts.push(`${preview} as 30-second previews`);
  if (missing) parts.push(`${missing} not found`);
  return `${items.length} ${items.length === 1 ? "song" : "songs"}: ${parts.join(", ")}`;
}

/** "lofi, jazz;  Bonobo" -> ["lofi", "jazz", "Bonobo"] */
export function parseTaste(text: string): string[] {
  return text.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean).slice(0, 8);
}

/** The cover-art id for an artist's picture (web.rs keeps their pictures under it). */
export function artistArtId(a: { name: string }): string {
  return "web:artist:" + squashName(a.name);
}

/** The cover-art id for an album: its own (web.rs keeps it under this), or a song's. */
export function albumArtId(a: AlbumHit): string {
  return a.tracks.length && !a.count ? "web:" + a.tracks[0].id : `web:album:${squashName(a.title)}|${squashName(a.artist)}`;
}

/** The cover-art id for a playlist a search found. */
export function playlistArtId(p: { id: string }): string {
  return "web:ytlist:" + p.id;
}

/** The cover-art id for one of Discover's playlists. */
export const mixArtId = (m: { id: string }) => "web:mix:" + m.id;

/** Suggestions worth showing: not what's typed already, and a few at most. */
export function worthSuggesting(q: string, found: string[], most = 6): string[] {
  const same = squashName(q);
  const seen = new Set([same]);
  return found.filter((s) => !seen.has(squashName(s)) && seen.add(squashName(s))).slice(0, most);
}

/** Which songs that can't be played to leave out of the results. One already on screen only goes
 *  when that moves nothing (`below`: it's further down than the screen) or at the end, all at
 *  once, so the list doesn't keep jumping while songs are being looked for. */
export function leftOut(tracks: string[], dead: (id: string) => boolean, was: { out: Set<string>; seen: Set<string> }, checked: boolean, below: (id: string) => boolean): { out: Set<string>; seen: Set<string> } {
  const out = new Set(tracks.filter((id) => dead(id) && (checked || was.out.has(id) || !was.seen.has(id) || below(id))));
  return { out, seen: new Set(tracks.filter((id) => !out.has(id))) };
}

/** The albums a search for albums found, then the ones only its songs know of. One entry
 * each, and an album's songs that were found go with it. */
export function mergeAlbums(asked: AlbumHit[], fromSongs: AlbumHit[]): AlbumHit[] {
  const key = (a: AlbumHit) => squashName(a.title) + "|" + squashName(a.artist.split(/, | feat\. | ft\. /)[0]);
  const by = new Map<string, AlbumHit>();
  for (const a of asked) if (!by.has(key(a))) by.set(key(a), { ...a });
  for (const a of fromSongs) {
    const e = by.get(key(a));
    if (!e) by.set(key(a), a);
    else if (!e.tracks.length) e.tracks = a.tracks;
  }
  return [...by.values()];
}

/** Letters and digits only, lowercase, accents dropped: like `search::squash` in Rust. */
export function squashName(s: string): string {
  return s.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
    .replace(/[&+]/g, "and").replace(/ß/g, "ss").replace(/(\p{L})\$|\$(\p{L})/gu, "$1s$2").replace(/[^\p{L}\p{N}]+/gu, "");
}

/** Wait until typing pauses: how long, in ms, for a search of this length. Short searches
 * match too much to be worth asking the libraries on every key; longer ones go quickly. */
export function searchDelay(q: string): number {
  const n = q.trim().length;
  return n === 0 ? 0 : n < 3 ? 260 : 140;
}

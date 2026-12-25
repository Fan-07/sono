// The public library and playlists: typed wrappers around app/src-tauri/src/web.rs.
import { invoke } from "@tauri-apps/api/core";
import type { Status } from "./api";

export type Source = "ytm" | "audius" | "archive" | "jamendo";
export type WebTrack = {
  id: string; source: Source; title: string; artist: string; album: string; duration: number;
  art: string | null; stream: string; downloadable: boolean; license: string | null; page: string | null; genre: string | null;
  album_id?: string | null; artist_id?: string | null;
};
export type CatalogItem = {
  id: string; kind: "album" | "artist" | "playlist"; title: string; subtitle: string; art: string | null; year: string | null;
};
export type Catalog = {
  query: string; songs: WebTrack[]; albums: CatalogItem[]; artists: CatalogItem[]; playlists: CatalogItem[]; failed: string[];
};
export type AlbumPage = {
  id: string; title: string; artist: string; artist_id: string | null; year: string | null; art: string | null; tracks: WebTrack[];
};
export type ArtistPage = {
  id: string; name: string; art: string | null; songs: WebTrack[]; albums: CatalogItem[]; singles: CatalogItem[];
};
export type PlaylistPage = {
  id: string; title: string; author: string; art: string | null; tracks: WebTrack[];
};
export type Found = { tracks: WebTrack[]; failed: string[] };
export type Sources = { ytm: boolean; audius: boolean; archive: boolean; jamendo: boolean };
export type Keys = { jamendo: string | null };
export type PItem = { title: string; artist: string; album: string; duration: number; local: string | null; web: WebTrack | null };
export type Playlist = {
  id: string; name: string; icon: string; picture: string | null; description: string;
  items: PItem[]; source: string | null; created: number;
};
export type ImportProgress = { done: number; total: number; found: number };

export const sourceNames: Record<Source, string> = { ytm: "YouTube Music", audius: "Audius", archive: "Internet Archive", jamendo: "Jamendo" };

export const webapi = {
  search: (query: string, sources?: Sources) => invoke<Found>("web_search", { query, sources }),
  catalog: (query: string) => invoke<Catalog>("web_catalog", { query }),
  album: (id: string) => invoke<AlbumPage>("web_album", { id }),
  artist: (id: string) => invoke<ArtistPage>("web_artist", { id }),
  onlinePlaylist: (id: string) => invoke<PlaylistPage>("web_playlist", { id }),
  suggest: (taste: string[]) => invoke<Found>("web_suggest", { taste }),
  keysGet: () => invoke<Keys>("web_keys_get"),
  keysSet: (keys: Keys) => invoke<void>("web_keys_set", { keys }),
  open: (url: string) => invoke<void>("web_open", { url }),
  play: (tracks: WebTrack[], start: number) => invoke<Status>("web_play", { tracks, start }),
  queue: (tracks: WebTrack[], next: boolean) => invoke<Status>("web_queue", { tracks, next }),
  download: (track: WebTrack) => invoke<{ path: string; existed: boolean }>("web_download", { track }),
  playlists: () => invoke<Playlist[]>("playlists_get"),
  save: (playlist: Playlist) => invoke<Playlist[]>("playlist_save", { playlist }),
  remove: (id: string) => invoke<Playlist[]>("playlist_delete", { id }),
  add: (id: string, localIds: string[], tracks: WebTrack[]) => invoke<Playlist[]>("playlist_add", { id, localIds, tracks }),
  playPlaylist: (id: string, start: number) => invoke<Status>("playlist_play", { id, start }),
  import: (input: string) => invoke<Playlist[]>("playlist_import", { input }),
  rematch: (id: string) => invoke<Playlist[]>("playlist_rematch", { id }),
};

/** A playlist entry's state: plays from a file, plays from the web, or wasn't found. */
export function itemKind(i: PItem): "local" | "web" | "missing" {
  return i.local ? "local" : i.web ? "web" : "missing";
}

/** "lofi, jazz;  Bonobo" -> ["lofi", "jazz", "Bonobo"] */
export function parseTaste(text: string): string[] {
  return text.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean).slice(0, 8);
}

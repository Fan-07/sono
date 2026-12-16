// The public library and playlists: typed wrappers around app/src-tauri/src/web.rs.
import { invoke } from "@tauri-apps/api/core";
import type { Status } from "./api";

export type Source = "audius" | "archive" | "jamendo" | "openverse" | "ccmixter";
export type WebTrack = {
  id: string; source: Source; title: string; artist: string; album: string; duration: number;
  art: string | null; stream: string; downloadable: boolean; license: string | null; page: string | null; genre: string | null; plays?: number | null;
};
export type Found = { tracks: WebTrack[]; failed: string[] };
export type Sources = { audius: boolean; archive: boolean; jamendo: boolean; openverse: boolean; ccmixter: boolean };
export type Keys = { jamendo: string | null };
export type PItem = { title: string; artist: string; album: string; duration: number; local: string | null; web: WebTrack | null };
export type Playlist = {
  id: string; name: string; icon: string; picture: string | null; description: string;
  items: PItem[]; source: string | null; created: number;
};
export type ImportProgress = { done: number; total: number; found: number };

export const sourceNames: Record<Source, string> = { audius: "Audius", archive: "Internet Archive", jamendo: "Jamendo", openverse: "Openverse", ccmixter: "ccMixter" };

export const webapi = {
  search: (query: string, sources?: Sources) => invoke<Found>("web_search", { query, sources }),
  suggest: (taste: string[]) => invoke<Found>("web_suggest", { taste }),
  keysGet: () => invoke<Keys>("web_keys_get"),
  keysSet: (keys: Keys) => invoke<void>("web_keys_set", { keys }),
  open: (url: string) => invoke<void>("web_open", { url }),
  play: (tracks: WebTrack[], start: number) => invoke<Status>("web_play", { tracks, start }),
  queue: (tracks: WebTrack[], next: boolean) => invoke<Status>("web_queue", { tracks, next }),
  download: (track: WebTrack) => invoke<{ path: string; existed: boolean }>("web_download", { track }),
  /** Fetch a song into the cache for Cipher (no download to the library); its path comes back. */
  cipherFetch: (track: WebTrack, hide: boolean) => invoke<string>("web_cipher_fetch", { track, hide }),
  /** Which of these online songs play with no internet (downloaded, or in the cache), by id. */
  offlineReady: (tracks: WebTrack[]) => invoke<string[]>("web_offline_ready", { tracks }),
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

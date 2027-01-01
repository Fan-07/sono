// Typed wrappers around the backend commands (app/src-tauri/src/commands.rs).
import { invoke } from "@tauri-apps/api/core";
import type { FirstRun } from "./firsttime";
import { plain } from "./plain";
import type { WebTrack } from "./webapi";

export type Track = {
  id: string; path: string; title: string; artist: string; album: string; album_id: string;
  /** Who the album belongs to, when the file says (empty: the artist). */
  album_artist?: string;
  track_no: number | null; disc: number | null; year: number | null; duration: number;
};
/** What to change in songs' tags; anything left out stays as it is. */
export type TagEdit = { title?: string; artist?: string; album?: string; album_artist?: string; genre?: string; year?: number };
export type Album = { id: string; title: string; artist: string; year: number | null; tracks: string[]; duration: number };
export type LibraryView = {
  folders: string[]; albums: Album[]; tracks: Track[];
  /** Merges that can be undone: the songs that joined another album. */
  merges?: { id: string; tracks: string[] }[];
};
/** After changing songs' files: how many worked, and which didn't (title, why). */
export type Edited = { library: LibraryView; done: number; failed: [string, string][]; merged?: string | null };
export type Storage = { songs: number; song_count: number; cache: number };
export type QItem = { id: string; path: string; title: string; artist: string; album: string; album_id: string; duration: number; url?: string; art?: string;
  /** Online songs, on the one that's playing: what downloading it takes. */
  song?: WebTrack };
/** A song's words: plain, and timed lines (seconds) when known. */
export type Lyrics = { plain: string; synced: { at: number; text: string }[]; instrumental: boolean; source: string };
/** Lines in another language: the one they were in, and one for each line asked about ("" = nothing to say). */
export type Translated = { from: string; lines: string[] };
export type Repeat = "off" | "all" | "one";
/** The sleep timer: when it stops (ms since 1970), or at the end of the song, or neither (off). */
export type SleepView = { ends_at: number | null; end_of_song: boolean };

export type Status = {
  track: QItem | null; position: number; duration: number; playing: boolean; volume: number;
  /** `duration` was measured: until all of a song is in, it's only what its name said. */
  exact?: boolean;
  /** Playback speed: 1 is normal, 0.1 to 10. */
  speed: number;
  shuffle: boolean; repeat: Repeat; index: number; count: number; loading: boolean; up_next: QItem[];
  /** Where in `up_next` the songs Sono chose begin (songs that go with the one playing). */
  similar_from?: number | null;
  /** Set when the playing song carries a hidden message. */
  hidden: { copies: number; locked: boolean } | null;
};
export type Frame = { bands: number[]; peaks: number[]; position: number; playing: boolean };
export type Found = { start: number; end: number; low_hz: number; high_hz: number; encrypted: boolean; bytes: number; confidence: number };
export type CipherInfo = { path: string; name: string; duration: number; sample_rate: number; max_hz: number; found: Found[] };
export type Graph = { width: number; height: number; t0: number; t1: number; levels: string };
export type RevealView =
  | { kind: "text"; text: string; found: Found }
  | { kind: "file"; name: string; size: number; found: Found };
export type CarrierInfo = {
  path: string; name: string; duration: number; sample_rate: number;
  capacity: [number, number, number]; lock_overhead: number; suggested_out: string;
};
export type Strength = "subtle" | "balanced" | "strong";
export type HideRequest = {
  message: string | null; file: string | null; passphrase: string | null; strength: Strength;
  band: number; ink_text: string | null; ink_image: string | null; out: string;
};
export type HideResult = { out: string; copies: number; message_bytes: number; capacity: number };
export type CliStatus = { path: string | null; version: string };
export type UpdateInfo = { current: string; latest: string; newer: boolean; page: string; command: string | null };

/** What the backend sends when something goes wrong. (asFail puts it in plain words.) */
export type Fail = { code: string; message: string };

export function asFail(e: unknown): Fail {
  if (e && typeof e === "object" && "message" in e) {
    const f = e as Partial<Fail>;
    return { code: f.code ?? "error", message: plain(String(f.message)) };
  }
  return { code: "error", message: plain(String(e)) };
}

export const api = {
  libraryGet: () => invoke<LibraryView>("library_get"),
  libraryAddFolder: (path: string) => invoke<LibraryView>("library_add_folder", { path }),
  libraryRemoveFolder: (path: string) => invoke<LibraryView>("library_remove_folder", { path }),
  libraryRescan: () => invoke<LibraryView>("library_rescan"),
  /** Change the tags of many songs, inside their files. */
  libraryEditTags: (ids: string[], edit: TagEdit) => invoke<Edited>("library_edit_tags", { ids, edit }),
  /** One artist gets another name on these songs; guests keep theirs. */
  libraryRenameArtist: (ids: string[], from: string, to: string) => invoke<Edited>("library_rename_artist", { ids, from, to }),
  /** These albums' songs join another album: its name, artist, year and cover. */
  libraryMergeAlbums: (from: string[], into: string) => invoke<Edited>("library_merge_albums", { from, into }),
  libraryUnmerge: (id: string) => invoke<Edited>("library_unmerge", { id }),
  cover: (albumId: string) => invoke<string | null>("cover", { albumId }),
  /** `whole`: all of them were asked for, so one that can't play is skipped. */
  playTracks: (ids: string[], start: number, whole = false) => invoke<Status>("play_tracks", { ids, start, whole }),
  playFiles: (paths: string[]) => invoke<Status>("play_files", { paths }),
  playIndex: (index: number) => invoke<Status>("play_index", { index }),
  queueAdd: (ids: string[], next: boolean) => invoke<Status>("queue_add", { ids, next }),
  queueRemove: (index: number) => invoke<Status>("queue_remove", { index }),
  /** Songs of Up next, each as its place in the play order and its id. */
  queueRemoveMany: (songs: [number, string][]) => invoke<Status>("queue_remove_many", { songs }),
  queuePlayNext: (songs: [number, string][]) => invoke<Status>("queue_play_next", { songs }),
  queueClear: () => invoke<Status>("queue_clear"),
  toggle: () => invoke<Status>("toggle"),
  pause: () => invoke<Status>("pause"),
  next: () => invoke<Status>("next"),
  prev: () => invoke<Status>("prev"),
  /** Whether to send "sono://beat" for each beat (Max animations). */
  setBeats: (on: boolean) => invoke<void>("set_beats", { on }),
  /** 2 = the visualizer is on screen, 1 = only a progress bar, 0 = window hidden. */
  setVisuals: (mode: 0 | 1 | 2) => invoke<void>("set_visuals", { mode }),
  seek: (seconds: number) => invoke<void>("seek", { seconds }),
  lyricsGet: (track: QItem) => invoke<Lyrics | null>("lyrics_get", { track }),
  lyricsTranslate: (lines: string[], to: string) => invoke<Translated>("lyrics_translate", { lines, to }),
  /** Keep playing songs that go with the last one when the queue ends. */
  setSimilar: (on: boolean) => invoke<Status>("set_similar", { on }),
  /** Leave for another kind of music, by someone else. */
  playDifferent: () => invoke<Status>("play_different"),
  setBlend: (on: boolean) => invoke<void>("set_blend", { on }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setSpeed: (speed: number) => invoke<Status>("set_speed", { speed }),
  /** Stop after `minutes`, or when this song ends, or (neither) turn the timer off. */
  sleepSet: (minutes: number | null, endOfSong = false) => invoke<SleepView>("sleep_set", { minutes, endOfSong }),
  sleepGet: () => invoke<SleepView>("sleep_get"),
  setShuffle: (on: boolean) => invoke<Status>("set_shuffle", { on }),
  setRepeat: (repeat: Repeat) => invoke<Status>("set_repeat", { repeat }),
  status: () => invoke<Status>("status"),
  cipherOpen: (path: string) => invoke<CipherInfo>("cipher_open", { path }),
  cipherGraph: (t0: number, t1: number, width: number, height: number, log: boolean) =>
    invoke<Graph>("cipher_graph", { t0, t1, width, height, log }),
  cipherReveal: (passphrase: string | null) => invoke<RevealView>("cipher_reveal", { passphrase }),
  cipherSaveRevealed: (path: string) => invoke<string>("cipher_save_revealed", { path }),
  carrierOpen: (path: string) => invoke<CarrierInfo>("carrier_open", { path }),
  hide: (req: HideRequest) => invoke<HideResult>("hide", { req }),
  cliStatus: () => invoke<CliStatus>("cli_status"),
  fileInfo: (path: string) => invoke<{ name: string; size: number }>("file_info", { path }),
  updateCheck: () => invoke<UpdateInfo>("update_check"),
  /** Installs that version: Linux runs the installer (maybe asking for the password), Windows opens it. */
  updateInstall: (version: string) => invoke<void>("update_install", { version }),
  /** Closes Sono and opens it again, to run a version that was just installed. */
  restartApp: () => invoke<void>("restart_app"),
  openGithub: (url: string) => invoke<void>("open_github", { url }),
  /** Phones: copies picked songs into Sono's own Music folder and adds them to the library. */
  /** Sono Offline: the phone's own songs. `ask`: Android may ask for permission. Null: nothing new. */
  phoneMusic: (ask: boolean) => invoke<LibraryView | null>("phone_music", { ask }),
  libraryImport: (paths: string[]) => invoke<LibraryView>("library_import", { paths }),
  /** Deletes a song Sono saved itself (added on a phone, or downloaded), and refreshes the library. */
  libraryDeleteOwn: (path: string) => invoke<LibraryView>("library_delete_own", { path }),
  /** How much room Sono's own songs and its stream cache take. */
  storageInfo: () => invoke<Storage>("storage_info"),
  /** Empties the stream cache (saved songs stay). */
  storageClearCache: () => invoke<Storage>("storage_clear_cache"),
  /** Phones: a song opened with Sono or shared to it (a content:// link), once. */
  firstRun: () => invoke<FirstRun>("first_run"),
  phoneTakeOpened: () => invoke<string | null>("phone_take_opened"),
  /** Computers: songs opened with Sono (Finder, the Dock icon, a file manager), once. */
  /** Mac: frost what's behind the see-through window. False where there's no such thing. */
  windowBlur: (on: boolean) => invoke<boolean>("window_blur", { on }),
  desktopTakeOpened: () => invoke<string[]>("desktop_take_opened"),
  /** Phones: colour behind the status/navigation bars and dark or light icons on them. */
  phoneBars: (background: string, dark: boolean) => invoke<void>("phone_bars", { background, dark }),
  /** Phones: hide the bars and keep the screen on (fullscreen visualizer). */
  phoneImmersive: (on: boolean) => invoke<void>("phone_immersive", { on }),
  /** Phones: whether Android's own player shows Sono's wave; pass true or false to change it. */
  phoneWave: (on: boolean | null = null) => invoke<boolean>("phone_wave", { on }),
  /** Phones: ask the home screen to add a Sono widget. False: it has to be added by hand. */
  phoneAddWidget: (which: "player" | "cover" | "mono") => invoke<boolean>("phone_add_widget", { which }),
};

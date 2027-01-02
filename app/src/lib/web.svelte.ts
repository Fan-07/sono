// State for the public library and playlists, shared by the Discover and Playlists screens.
import { listen } from "@tauri-apps/api/event";
import { app } from "./store.svelte";
import { api } from "./api";
import { ask } from "@tauri-apps/plugin-dialog";
import { buzz, phone } from "./platform";
import { net } from "./net.svelte";
import { standalone } from "./standalone";
import { LIKED, fromFile, fromWeb, songKeys } from "./liked";
import { genresIn, type Genre } from "./genres";
import { webapi, parseTaste, importSummary, type Found, type ImportProgress, type Keys, type OfflineProgress, type Playlist, type WebTrack, type Batch, type PItem, downloadSummary } from "./webapi";

/** A list of strings saved in localStorage; anything damaged reads as empty instead of
 *  stopping the whole app from opening. */
function readList(key: string): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

class Web {
  // (raw: it's always replaced whole, and watching every field of every song in it is slow)
  playlists = $state.raw<Playlist[]>([]);
  /** The playlist open on the Playlists screen. */
  openId = $state<string | null>(null);
  /** Words that steer "For you", like "lofi, jazz, Bonobo". */
  taste = $state(localStorage.getItem("sono.taste") ?? "");
  keys = $state<Keys>({ jamendo: null, tidal_url: null });
  /** Songs saved for offline, by id: shows a tick instead of the download button. */
  saved = $state<Set<string>>(new Set(readList("sono.saved")));
  /** What's really on this device, for songs on screen: a downloaded song still counts after
   *  Sono was reinstalled (`saved` is forgotten then), and a deleted one doesn't. */
  private here = $state<Map<string, boolean>>(new Map());
  private asking = new Map<string, WebTrack>();
  /** Every song asked about so far, to ask again after some are deleted. */
  private looked = new Map<string, WebTrack>();
  /** Where Sono keeps the songs it saved itself: the ones that can be deleted. */
  private ownMusic = $state("");
  saving = $state<Set<string>>(new Set());
  /** Streaming-only songs saved for offline inside the app, by id. */
  kept = $state<Set<string>>(new Set());
  /** Catalog songs whose on-demand full-copy lookup actually ran and found nothing. */
  missing = $state<Set<string>>(new Set());
  /** How far each downloaded playlist has got, by playlist id. */
  offline = $state<Record<string, OfflineProgress>>({});
  /** The "Download all" running now (or that just ended). */
  batch = $state<Batch | null>(null);
  /** Playlists whose download was started here: their summary is said when they finish. */
  private telling = new Set<string>();
  /** The "Add to playlist" picker, when open. */
  picker = $state<{ localIds: string[]; tracks: WebTrack[] } | null>(null);
  /** The playlist being brought over (or searched again) right now: its songs are being looked up. */
  importing = $state<ImportProgress | null>(null);
  /** Playlists to download as soon as their songs have been looked up. */
  private thenDownload = new Set<string>();
  private refreshing = 0;
  /** The ⋯ menu on an online song, when open. */
  menu = $state<{ x: number; y: number; tracks: WebTrack[]; local?: string[]; /** queues them itself (a playlist's own mix of both kinds) */ queue?: (next: boolean) => void } | null>(null);
  /** What YouTube's own player is showing, when it's open. */
  video = $state<WebTrack | null>(null);
  forYou = $state<Found | null>(null);
  forYouFor = "";
  private started = false;

  async init() {
    if (this.started) return;
    this.started = true;
    await listen<ImportProgress>("sono://import", (e) => this.lookedUp(e.payload)).catch(() => {});
    await listen("sono://playlists", () => webapi.playlists().then((all) => this.setPlaylists(all), () => {})).catch(() => {});
    await listen<OfflineProgress>("sono://offline", (e) => {
      const p = e.payload;
      this.offline = { ...this.offline, [p.id]: p };
      if (!p.running && this.telling.delete(p.id)) {
        app.say(downloadSummary({ saved: p.done, kept: 0, none: p.none, failed: p.failed }));
        api.libraryGet().then((l) => (app.library = l), () => {});
      }
      // songs that began as previews are full ones now
      if (!p.running) webapi.playlists().then((all) => this.setPlaylists(all), () => {});
    }).catch(() => {});
    await listen<Batch>("sono://downloads", (e) => {
      if (this.batch && this.batch.job && e.payload.job !== this.batch.job && this.batch.running) return;
      this.batch = e.payload;
      if (!e.payload.running) {
        app.say(downloadSummary(e.payload));
        api.libraryGet().then((l) => (app.library = l), () => {});
      }
    }).catch(() => {});
    this.playlists = (await app.run(webapi.playlists())) ?? [];
    this.keys = (await app.run(webapi.keysGet())) ?? { jamendo: null, tidal_url: null };
    this.kept = new Set((await webapi.kept().catch(() => [])) ?? []);
    this.ownMusic = (await webapi.ownMusic().catch(() => "")) || "";
    await this.resumeDownloads();
    // a download the internet cut short carries on once it's back
    net.onBack(() => this.resumeDownloads());
  }

  /** Fetch what's still missing from downloaded playlists (after a restart, or offline). */
  async resumeDownloads() {
    const all = await webapi.offlineProgress().catch(() => [] as OfflineProgress[]);
    this.offline = { ...this.offline, ...Object.fromEntries(all.map((p) => [p.id, p])) };
    if (!net.online) return;
    for (const p of all) if (p.done < p.total && !p.running) await webapi.downloadPlaylist(p.id, true).catch(() => {});
  }

  /** Count again how many of a playlist's songs are on this device. */
  async count(id: string) {
    const c = await webapi.playlistCount(id).catch(() => undefined);
    if (c) this.offline = { ...this.offline, [id]: c };
    return c;
  }

  /** Some of a playlist's songs were looked up: show them, and say how it went at the end. */
  private async lookedUp(p: ImportProgress) {
    this.importing = p.running ? p : null;
    if (p.running && Date.now() - this.refreshing < 1200) return;
    this.refreshing = Date.now();
    if (p.running) {
      // (just its songs: all the playlists with all their pictures is a lot to read every second)
      const items = await webapi.playlistSongs(p.id).catch(() => null);
      if (items) this.playlists = this.playlists.map((x) => (x.id === p.id ? { ...x, items } : x));
      return;
    }
    const all = await webapi.playlists().catch(() => undefined);
    this.setPlaylists(all);
    const list = all?.find((x) => x.id === p.id);
    if (!list) return;
    await this.count(p.id); // more were found: there may be more to download now
    if (p.total) app.say(importSummary(list.items));
    if (this.thenDownload.delete(p.id) && !list.offline) this.downloadList(list);
  }

  /** Playlists whose "is it this one?" questions popped up by themselves already. */
  asked = new Set<string>();

  /** Show a playlist (it lives in Library). */
  show(id: string) {
    this.openId = id;
    app.libraryTab = "playlists";
    app.screen = "library";
  }

  /** Download a playlist's songs that aren't on this device yet. */
  async downloadList(p: Playlist) {
    const had = this.offline[p.id] ?? { id: p.id, done: 0, total: 0, failed: 0, none: 0, local: 0 };
    this.offline = { ...this.offline, [p.id]: { ...had, running: true } };
    this.telling.add(p.id);
    this.setPlaylists(await app.run(webapi.downloadPlaylist(p.id)));
    // (offline: it's marked now, and downloads once the internet's back)
    this.setPlaylists(await webapi.playlists().catch(() => undefined));
    if (!net.online) this.offline = { ...this.offline, [p.id]: { ...this.offline[p.id], running: false } };
  }

  /** Remove a playlist's download. */
  async undownload(p: Playlist) {
    const all = await app.run(webapi.undownloadPlaylist(p.id));
    if (!all) return;
    this.telling.delete(p.id);
    this.setPlaylists(all);
    const c = await this.count(p.id);
    const left = c ? c.done + c.local : 0;
    app.say(left ? `Download removed. ${left} ${left === 1 ? "song is" : "songs are"} still in your library` : "Download removed: it plays online again");
  }

  /** Download many songs (search results, an album, an artist's songs). */
  async downloadAll(tracks: WebTrack[]) {
    if (this.batch?.running) return app.say("Still downloading the last lot");
    if (!tracks.length) return;
    this.batch = { job: "", total: tracks.length, done: 0, saved: 0, kept: 0, none: 0, failed: 0, running: true };
    const job = await app.run(webapi.downloadAll(tracks));
    if (job === undefined) this.batch = null;
    else {
      if (this.batch && !this.batch.job) this.batch = { ...this.batch, job };
      app.say(`Downloading ${tracks.length} ${tracks.length === 1 ? "song" : "songs"}…`);
    }
  }

  /** "Save for offline" on a streaming-only song, or undo it. */
  async toggleKeep(t: WebTrack) {
    if (this.saving.has(t.id)) return;
    if (this.kept.has(t.id)) {
      if (!(await app.run(webapi.unkeep(t.id).then(() => true)))) return;
      this.kept = new Set([...this.kept].filter((x) => x !== t.id));
      app.say("Removed from offline");
      return;
    }
    this.saving = new Set([...this.saving, t.id]);
    const ok = (await app.run(webapi.keep(t).then(() => true))) ?? false;
    this.saving = new Set([...this.saving].filter((x) => x !== t.id));
    if (!ok) return;
    this.kept = new Set([...this.kept, t.id]);
    app.say(`“${t.title}” plays offline now`);
  }

  openMenu(e: MouseEvent, tracks: WebTrack[], local?: string[], queue?: (next: boolean) => void) {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "contextmenu") buzz(); // a long-press on a phone
    let { clientX: x, clientY: y } = e;
    if (!x && !y && e.currentTarget instanceof HTMLElement) {
      const r = e.currentTarget.getBoundingClientRect();
      x = r.right;
      y = r.bottom;
    }
    this.menu = { x, y, tracks, local, queue };
  }

  get tasteWords() {
    return parseTaste(this.taste);
  }

  /** The genres among their words: picked on the welcome screen, or typed in Discover. */
  get genres(): Genre[] {
    return genresIn(this.tasteWords);
  }

  setTaste(text: string) {
    this.taste = text;
    localStorage.setItem("sono.taste", text);
  }

  /** Fetch "For you" again if the taste changed since last time (or `force`). */
  async loadForYou(force = false) {
    const key = this.tasteWords.join("|").toLowerCase();
    if (!force && this.forYou && key === this.forYouFor) return;
    this.forYouFor = key;
    this.forYou = null;
    const f = await app.run(webapi.suggest(this.tasteWords, true));
    // (offline: an empty answer; the Discover screen shows its offline note, and asks again
    // once the internet's back)
    if (this.forYouFor === key) this.forYou = f ?? { tracks: [], failed: ["everything"] };
  }

  async setKeys(k: Keys) {
    await app.run(webapi.keysSet(k));
    this.keys = k;
  }

  /** `any`: the list was asked for, not the song at `start`: one that can't play is skipped. */
  play(list: WebTrack[], start: number, any = false) {
    app.apply(webapi.play(list, start, any));
  }

  queue(tracks: WebTrack[], next: boolean) {
    return this.queued(webapi.queue(tracks, next), next);
  }

  /** Line up some of a playlist's songs, by their places in it. */
  queuePlaylist(id: string, places: number[], next: boolean) {
    return this.queued(webapi.queuePlaylist(id, places, next), next);
  }

  private async queued(asking: ReturnType<typeof webapi.queue>, next: boolean) {
    const wasEmpty = !app.status.track;
    const s = await app.run(asking);
    if (!s) return;
    app.status = s;
    if (!wasEmpty) app.say(next ? "Playing next" : "Added to queue");
  }

  /** Whether this song has been downloaded (or is here anyway). */
  has(t: WebTrack) {
    return this.here.get(t.id) ?? this.saved.has(t.id);
  }

  /** Find out whether a song that came on screen is on this device. A whole list that
   *  appears at once is asked about in one go. */
  look(t: WebTrack) {
    if (!this.asking.size) setTimeout(() => this.ask(), 0);
    this.asking.set(t.id, t);
    this.looked.set(t.id, t);
  }

  private async ask() {
    const tracks = [...this.asking.values()];
    this.asking.clear();
    const found = await webapi.haveThese(tracks).catch(() => null);
    if (!found) return;
    const ids = new Set(found);
    if (tracks.every((t) => this.here.get(t.id) === ids.has(t.id))) return;
    const here = new Map(this.here);
    for (const t of tracks) here.set(t.id, ids.has(t.id));
    this.here = here;
  }

  /** The files of these songs of yours that Sono saved itself: your own music stays out of it. */
  ownFiles(localIds: string[]): string[] {
    const dir = this.ownMusic.replace(/[\\/]+$/, "");
    if (!dir) return [];
    const ids = new Set(localIds);
    return app.library.tracks.filter((t) => ids.has(t.id) && t.path.startsWith(dir) && /[\\/]/.test(t.path[dir.length] ?? "")).map((t) => t.path);
  }

  /** Delete downloaded songs for good, once they've said so. `title`: when it's just one. */
  async deleteSongs(paths: string[], count: number, title?: string) {
    const what = title ? `“${title}”` : `${count} songs`;
    const stays = standalone // (Sono Offline never goes online)
      ? `Playlists keep a gap where ${title ? "it was" : "they were"}.`
      : title
        ? "It stays in your playlists, and plays online when Sono can find it there."
        : "They stay in your playlists, and play online when Sono can find them there.";
    const sure = await ask(`${what} will be deleted from this ${phone ? "phone" : "computer"} for good. ${stays}`, {
      title: title ? "Delete this song?" : "Delete these songs?",
      kind: "warning",
      okLabel: "Delete",
      cancelLabel: "Keep",
    });
    if (!sure) return;
    const r = await app.run(webapi.deleteSongs(paths));
    if (!r) return;
    app.library = r.library;
    this.setPlaylists(r.playlists);
    this.kept = new Set(r.kept);
    // the ticks on screen: what's here has changed
    for (const t of [...this.looked.values()]) this.look(t);
    if (r.failed.length) app.oops(r.failed[0]);
    else app.say(title ? `Deleted ${what}` : `${count} songs deleted`);
  }

  /** A song that was downloaded and has been deleted since: it can be downloaded again. */
  forgetSaved(id: string) {
    if (this.here.get(id)) this.here = new Map(this.here).set(id, false);
    if (this.saved.has(id)) {
      this.saved = new Set([...this.saved].filter((x) => x !== id));
      localStorage.setItem("sono.saved", JSON.stringify([...this.saved]));
    }
    if (this.kept.has(id)) this.kept = new Set([...this.kept].filter((x) => x !== id));
  }

  async download(t: WebTrack) {
    if (this.saving.has(t.id) || this.has(t)) return;
    this.saving = new Set([...this.saving, t.id]);
    let r: { path: string; existed: boolean } | undefined;
    try {
      r = await webapi.download(t);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e);
      if (msg.toLowerCase().includes("no full copy")) {
        this.missing = new Set([...this.missing, t.id]);
      }
      app.say(msg);
    } finally {
      this.saving = new Set([...this.saving].filter((x) => x !== t.id));
    }
    if (!r) return;
    if (this.missing.has(t.id)) {
      this.missing = new Set([...this.missing].filter((x) => x !== t.id));
    }
    this.saved = new Set([...this.saved, t.id]);
    this.here = new Map(this.here).set(t.id, true);
    localStorage.setItem("sono.saved", JSON.stringify([...this.saved]));
    app.library = await api.libraryGet();
    app.say(r.existed ? "Already in your library" : `Saved “${t.title}” to your library`);
  }

  /** Liked songs, once anything has been liked. */
  liked = $derived(this.playlists.find((p) => p.id === LIKED) ?? null);
  private likedKeys = $derived(new Set(this.liked?.items.flatMap(songKeys)));

  isLiked(song: PItem) {
    return songKeys(song).some((k) => this.likedKeys.has(k));
  }

  /** Like songs, or take them out of Liked songs again. */
  async like(songs: PItem[], on: boolean) {
    const keys = new Set(songs.flatMap(songKeys));
    // (what's taken out is what's in there, which can be another copy of the song)
    const which = on ? songs.filter((s) => !this.isLiked(s)) : (this.liked?.items.filter((i) => songKeys(i).some((k) => keys.has(k))) ?? []);
    if (!which.length) return;
    const all = await app.run(webapi.like(which, on));
    if (!all) return;
    this.setPlaylists(all);
    const done = on ? "added to" : "removed from";
    app.say(songs.length === 1 ? `${on ? "Added to" : "Removed from"} Liked songs` : `${which.length} ${which.length === 1 ? "song" : "songs"} ${done} Liked songs`);
  }

  /** Songs picked in a list, as Liked songs keeps them (without what can't be liked). */
  likeable(localIds: string[], tracks: WebTrack[]): PItem[] {
    const ids = new Set(localIds);
    const files = ids.size ? app.library.tracks.filter((t) => ids.has(t.id)).map(fromFile) : [];
    return [...files, ...tracks.flatMap((t) => fromWeb(t) ?? [])];
  }

  setPlaylists(p: Playlist[] | undefined) {
    if (p) this.playlists = p;
  }

  async save(p: Playlist) {
    const all = await app.run(webapi.save(p));
    this.setPlaylists(all);
    return all;
  }

  async addTo(id: string, localIds: string[], tracks: WebTrack[]) {
    this.picker = null;
    if (id === LIKED) return this.like(this.likeable(localIds, tracks), true);
    const all = await app.run(webapi.add(id, localIds, tracks));
    this.setPlaylists(all);
    const name = this.playlists.find((p) => p.id === id)?.name ?? "playlist";
    const n = localIds.length + tracks.length;
    if (all) app.say(n === 1 ? `Added to ${name}` : `${n} songs added to ${name}`);
  }

  /** Open a long mix (source "youtube"). It's a video, not a song Sono has the audio of. */
  async watch(t: WebTrack) {
    if (net.offlineMode || !net.online) return app.say("You're offline, and YouTube needs the internet");
    const s = await app.run(api.pause());
    if (s) app.status = s;
    this.video = t;
  }

  /** Bring a playlist over. It's there by name at once; its songs are looked up after that. */
  async importFrom(input: string, download = false) {
    this.importing = { id: "", running: true, done: 0, total: 0, found: 0, full: 0 };
    const all = await app.run(webapi.import(input));
    if (!all) {
      this.importing = null;
      return false;
    }
    this.setPlaylists(all);
    const id = all[0]?.id ?? null;
    if (id && download) this.thenDownload.add(id);
    this.openId = id;
    return true;
  }

  /** Look again for a playlist's missing songs. */
  async rematch(id: string) {
    this.importing = { id, running: true, done: 0, total: 0, found: 0, full: 0 };
    this.asked.delete(id);
    if (!(await app.run(webapi.rematch(id)))) this.importing = null;
  }
}

export const web = new Web();

/** Shrink a picked image to a square `data:` URL (keeps playlists.json small). */
export function squareImage(file: File, size = 480): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("couldn't read that picture"));
    reader.onload = () => {
      const img = new Image();
      img.onload = () => {
        const c = document.createElement("canvas");
        c.width = c.height = size;
        const s = Math.min(img.width, img.height);
        c.getContext("2d")!.drawImage(img, (img.width - s) / 2, (img.height - s) / 2, s, s, 0, 0, size, size);
        resolve(c.toDataURL("image/jpeg", 0.86));
      };
      img.onerror = () => reject(new Error("that file isn't a picture Sono can read"));
      img.src = reader.result as string;
    };
    reader.readAsDataURL(file);
  });
}

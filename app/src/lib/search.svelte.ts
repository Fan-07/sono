// Search as you type, Spotify style: results update while you type (each library's songs
// show as soon as it answers), recent searches stay until you remove them, and so do the
// songs you've played. The ranking itself happens in Rust (crates/sono-core/src/search.rs).
import { listen } from "@tauri-apps/api/event";
import { app } from "./store.svelte";
import { api } from "./api";
import { net } from "./net.svelte";
import { skin } from "./skin.svelte";
import { leavePlayer } from "./zoom";
import { firstOf } from "./artists";
import { webapi, searchDelay, mergeAlbums, type ArtistHit, type AlbumHit, type AlbumSongs, type Played, type SearchEntry, type SearchUpdate, type Sources, type WebTrack } from "./webapi";

export type Filter = "all" | "songs" | "artists" | "albums" | "yours";
/** A page opened from the results: an artist's songs or an album's. */
export type Page = { kind: "artist"; artist: ArtistHit; tracks: WebTrack[] | null; failed?: boolean; /** opened from the player: back goes there */ fromPlayer?: boolean } | { kind: "album"; album: AlbumHit; tracks: WebTrack[] | null; from?: [string, string | null][]; failed?: boolean };

class Search {
  query = $state(sessionStorage.getItem("sono.discover.q") ?? "");
  /** The newest answer for the current search. */
  update = $state<SearchUpdate | null>(null);
  /** The albums a search for albums found, and for which words. */
  private asked = $state<{ q: string; albums: AlbumHit[] } | null>(null);
  filter = $state<Filter>("all");
  page = $state<Page | null>(null);
  history = $state<SearchEntry[]>([]);
  recent = $state<Played[]>([]);
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private started = false;
  /** The search that was last saved to recent searches (so pausing doesn't save it twice). */
  private savedFor = "";
  private saveTimer: ReturnType<typeof setTimeout> | undefined;

  async init() {
    if (this.started) return;
    this.started = true;
    await listen<SearchUpdate>("sono://search", (e) => {
      if (e.payload.seq !== this.seq) return;
      // a similar earlier search's songs only fill an empty screen; they never replace
      // real answers already showing
      if (e.payload.provisional && this.update?.query === e.payload.query && !this.update.provisional) return;
      this.update = e.payload;
    }).catch(() => {});
    await listen("sono://played", () => this.loadRecent()).catch(() => {});
    this.history = (await app.run(webapi.history())) ?? [];
    this.loadRecent();
    if (this.query.trim()) this.run(false);
  }

  async loadRecent() {
    this.recent = (await webapi.recent().catch(() => null)) ?? this.recent;
  }

  get albums(): AlbumHit[] {
    const u = this.update;
    if (!u) return [];
    return mergeAlbums(this.asked?.q === u.query.trim() ? this.asked.albums : [], u.results.albums);
  }

  get searching() {
    return !!this.update && !this.update.done;
  }

  /** Every key press: search once typing pauses. */
  type(q: string, sources?: Sources) {
    this.query = q;
    this.page = null;
    sessionStorage.setItem("sono.discover.q", q);
    clearTimeout(this.timer);
    clearTimeout(this.saveTimer);
    if (!q.trim()) {
      this.seq++;
      this.update = null;
      return;
    }
    this.timer = setTimeout(() => this.run(true, sources), searchDelay(q));
    // a search you stop typing at for a while counts as a recent search
    this.saveTimer = setTimeout(() => this.remember({ kind: "query", text: this.query.trim() }), 2500);
  }

  /** Enter: search right away, the last word as a whole word. */
  submit(sources?: Sources) {
    clearTimeout(this.timer);
    clearTimeout(this.saveTimer);
    this.page = null;
    this.run(false, sources);
    this.remember({ kind: "query", text: this.query.trim() });
  }

  run(typing: boolean, sources?: Sources) {
    const q = this.query.trim();
    if (!q) return;
    const seq = ++this.seq;
    app.run(webapi.searchLive(seq, q, sources, typing));
    if (this.asked?.q === q) return;
    webapi.albums(q).then((albums) => { if (seq === this.seq) this.asked = { q, albums }; }).catch(() => {});
  }

  clear() {
    this.type("");
    this.filter = "all";
  }

  /** Search for an entry from recent searches again. */
  again(e: SearchEntry, sources?: Sources) {
    this.query = e.kind === "query" ? e.text : e.text;
    sessionStorage.setItem("sono.discover.q", this.query);
    this.submit(sources);
  }

  async remember(e: SearchEntry) {
    if (!e.text.trim()) return;
    if (e.kind === "query") {
      if (this.savedFor === e.text.toLowerCase()) return;
      this.savedFor = e.text.toLowerCase();
    }
    this.history = (await webapi.historyAdd(e).catch(() => null)) ?? this.history;
  }

  async forget(e: SearchEntry) {
    this.history = this.history.filter((x) => x !== e);
    this.history = (await app.run(webapi.historyRemove(e))) ?? this.history;
  }

  async clearHistory() {
    this.history = [];
    await app.run(webapi.historyClear());
    this.savedFor = "";
  }

  async forgetPlayed(id: string | null) {
    this.recent = id ? this.recent.filter((p) => p.item.id !== id) : [];
    this.recent = (await app.run(webapi.recentForget(id))) ?? this.recent;
    if (!id) app.say("Recently played cleared");
  }

  playRecent(i: number) {
    app.apply(webapi.recentPlay(...this.alone(this.recent.map((p) => p.item.id), i)));
  }

  /** What a tap on one song in a list of results plays: the results only share a word with each
   *  other, so songs that go with it follow, not the next result. */
  private alone<T>(list: T[], i: number): [T[], number] {
    return app.similar && list[i] ? [[list[i]], 0] : [list, i];
  }

  /** Play an online song from the results; it goes into recent searches.
   *  `whole`: the list plays on in its order (an album, an artist's songs, Play all). */
  playSong(list: WebTrack[], i: number, whole = false) {
    const t = list[i];
    if (t) this.remember({ kind: "song", text: t.title, track: t });
    app.apply(webapi.play(...(whole ? ([list, i] as [WebTrack[], number]) : this.alone(list, i))));
  }

  /** Play one of your own songs from the results. */
  playLocal(ids: string[], i: number) {
    const t = app.library.tracks.find((x) => x.id === ids[i]);
    if (t) this.remember({ kind: "local", text: t.title, local: t.id });
    app.apply(api.playTracks(...this.alone(ids, i)));
  }

  /** An artist's name was tapped in the player: their page, or their songs in Library when
   *  there's no internet (or no Discover). */
  artistOf(name: string) {
    if (!net.online || net.offlineMode || !skin.bar.tabs.includes("discover")) return this.inLibrary(name);
    this.query = name;
    sessionStorage.setItem("sono.discover.q", name);
    if (this.started) this.run(false); // (otherwise Discover starts it when it opens)
    this.openArtist({ name, art: null, songs: 0, plays: 0, followers: null, id: null }, true);
    leavePlayer(() => (app.screen = "discover"));
  }

  /** Library, with only this artist's songs. */
  inLibrary(name: string) {
    app.librarySearch = name;
    app.libraryTab = "songs";
    leavePlayer(() => (app.screen = "library"));
  }

  /** Close an artist's or album's page: back to the results, or to the player it came from. */
  closePage() {
    const toPlayer = this.page?.kind === "artist" && this.page.fromPlayer;
    this.page = null;
    if (toPlayer) app.screen = "listen";
  }

  async openArtist(a: ArtistHit, fromPlayer = false) {
    this.remember({ kind: "artist", text: a.name, artist: a });
    const page: Page = { kind: "artist", artist: a, tracks: null, fromPlayer };
    this.page = page;
    let who = a;
    let tracks = await webapi.artist(a.name, a.id).catch(() => null);
    // two artists written as one, and nobody goes by that name: the first of them
    if (fromPlayer && tracks && !tracks.length && firstOf(a.name) !== a.name) {
      who = { ...a, name: firstOf(a.name) };
      tracks = await webapi.artist(who.name, null).catch(() => null);
    }
    if (this.page?.kind === "artist" && this.page.artist.name === a.name) this.page = { ...page, artist: tracks?.length ? who : a, tracks: tracks ?? [], failed: !tracks };
  }

  /** The search found some of the album's songs: get them all. One place's list shows at
   *  once, then the one all the places agree on. When both fail or take too long, the songs
   *  the search found are shown, and the page says so. */
  async openAlbum(al: AlbumHit) {
    this.page = { kind: "album", album: al, tracks: null };
    const opened = this.page;
    // closed, or something else opened, while waiting
    const here = () => this.page === opened;
    const show = (got: AlbumSongs) => {
      const now = opened as Extract<Page, { kind: "album" }>;
      // the same songs again: leave the list alone, someone may be about to tap it
      if (now.tracks?.map((t) => t.id).join() !== got.tracks.map((t) => t.id).join()) now.tracks = got.tracks;
      now.from = got.from;
      now.failed = false;
    };
    let whole = false;
    webapi.album(al, true).then((got) => { if (here() && !whole && got.tracks.length) show(got); }).catch(() => {});
    const slow = new Promise<null>((r) => setTimeout(() => r(null), 15_000));
    const got = await Promise.race([webapi.album(al).catch(() => null), slow]);
    if (!here()) return;
    whole = true;
    if (got?.tracks.length) show(got);
    else if (!(opened as Extract<Page, { kind: "album" }>).tracks) Object.assign(opened, { tracks: al.tracks, failed: true });
  }
}

export const search = new Search();

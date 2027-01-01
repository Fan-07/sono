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
import { Picking } from "./selection.svelte";
import { web } from "./web.svelte";
import { tick } from "svelte";
import { webapi, leftOut, searchDelay, mergeAlbums, worthSuggesting, type Extras, type Lasting, type ListedSong, type Blend, type Mix, type Station, type Home, type PlaylistHit, type ArtistHit, type AlbumHit, type AlbumSongs, type Played, type SearchEntry, type SearchUpdate, type Sources, type WebTrack } from "./webapi";

export type Filter = "all" | "songs" | "artists" | "albums" | "playlists" | "moods" | "mixes" | "radio" | "yours";
/** A page opened from the results: an artist's songs, an album's or a playlist's. */
export type Page = { kind: "artist"; artist: ArtistHit; tracks: WebTrack[] | null; failed?: boolean; /** opened from the player: back goes there */ fromPlayer?: boolean; albums?: AlbumHit[]; /** the rest of their songs are on the way */ filling?: boolean; /** every song is listed, not just the best known */ all?: boolean } | { kind: "album"; album: AlbumHit; tracks: WebTrack[] | null; from?: [string, string | null][]; failed?: boolean; /** the artist's page it was opened from */ back?: Page } | { kind: "playlist"; list: PlaylistHit; tracks: ListedSong[] | null; failed?: boolean } | { kind: "mix"; of: Station | Mix | Blend; tracks: WebTrack[] | null; failed?: boolean };

class Search {
  query = $state(sessionStorage.getItem("sono.discover.q") ?? "");
  /** The newest answer for the current search. */
  update = $state<SearchUpdate | null>(null);
  /** The albums a search for albums found, and for which words. */
  private asked = $state<{ q: string; albums: AlbumHit[] } | null>(null);
  /** The playlists and long mixes found, and for which words. */
  private more = $state<({ q: string } & Extras) | null>(null);
  /** The free mixes and radio stations found, and for which words. */
  private leftOn = $state<({ q: string } & Lasting) | null>(null);
  /** What the words typed so far could become. Gone once a search is picked or sent. */
  suggestions = $state<string[]>([]);
  private suggestSeq = 0;
  private suggestTimer: ReturnType<typeof setTimeout> | undefined;
  /** Songs of this search that can't be played, and aren't listed. */
  out = $state<Set<string>>(new Set());
  /** List them too. */
  showAll = $state(false);
  private seen = new Set<string>();
  private outFor = "";
  filter = $state<Filter>("all");
  page = $state<Page | null>(null);
  /** Songs being picked in the results. */
  picking = new Picking();
  history = $state<SearchEntry[]>([]);
  recent = $state<Played[]>([]);
  private seq = 0;
  /** Albums, playlists, mixes and radio still being asked for. */
  private extrasLeft = $state(0);
  private lastSources: Sources | undefined;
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
      this.show(e.payload);
    }).catch(() => {});
    await listen("sono://played", () => this.loadRecent()).catch(() => {});
    this.history = (await app.run(webapi.history())) ?? [];
    this.loadRecent();
    webapi.genresReady(web.tasteWords).catch(() => {});
    if (this.query.trim()) this.run(false);
  }

  /** The songs to list: those that can be played, unless the others were asked for. */
  get tracks(): WebTrack[] {
    const all = this.update?.results.tracks ?? [];
    return this.showAll || !this.out.size ? all : all.filter((t) => !this.out.has(t.id));
  }

  private show(u: SearchUpdate) {
    if (u.query !== this.outFor) {
      this.outFor = u.query;
      this.showAll = false;
      this.out = this.seen = new Set();
    }
    const dead = new Set(u.results.tracks.filter((t) => t.missing).map((t) => t.id));
    const rows = new Map<string, number>();
    for (const r of document.querySelectorAll<HTMLElement>(".results [data-song]")) {
      // (a song can be listed twice: the higher one counts)
      if (!rows.has(r.dataset.song!)) rows.set(r.dataset.song!, r.getBoundingClientRect().top);
    }
    const now = leftOut(u.results.tracks.map((t) => t.id), (id) => dead.has(id), { out: this.out, seen: this.seen }, u.checked, (id) => (rows.get(id) ?? Infinity) > innerHeight);
    // what's being looked at stays where it is when rows above it go
    const kept = [...rows].find(([id, top]) => top >= 0 && top < innerHeight && !now.out.has(id));
    const going = !this.showAll && [...now.out].some((id) => !this.out.has(id) && (rows.get(id) ?? 0) < 0);
    this.out = now.out;
    this.seen = now.seen;
    this.update = u;
    if (kept && going) tick().then(() => {
      const row = document.querySelector<HTMLElement>(`.results [data-song="${CSS.escape(kept[0])}"]`);
      let box = row?.parentElement;
      while (box && !(box.scrollHeight > box.clientHeight && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
      if (row && box) box.scrollTop += row.getBoundingClientRect().top - kept[1];
    });
  }

  async loadRecent() {
    this.recent = (await webapi.recent().catch(() => null)) ?? this.recent;
  }

  get albums(): AlbumHit[] {
    const u = this.update;
    if (!u) return [];
    return mergeAlbums(this.asked?.q === u.query.trim() ? this.asked.albums : [], u.results.albums);
  }

  get extras(): Extras {
    return this.update && this.more?.q === this.update.query.trim() ? this.more : { playlists: [], mixes: [] };
  }

  get lasting(): Lasting {
    return this.update && this.leftOn?.q === this.update.query.trim() ? this.leftOn : { mixes: [], stations: [] };
  }

  /** Ask what's being typed. The last suggestions stay up meanwhile when they still fit. */
  private suggest(q: string, sources?: Sources) {
    clearTimeout(this.suggestTimer);
    const seq = ++this.suggestSeq;
    const typed = q.trim().toLowerCase();
    this.suggestions = this.suggestions.filter((s) => typed && s !== typed && s.startsWith(typed));
    if (typed.length < 2 || !net.online || net.offlineMode) return;
    this.suggestTimer = setTimeout(async () => {
      const found = await webapi.complete(q.trim(), web.tasteWords, sources?.ytm === false).catch(() => null);
      if (found && seq === this.suggestSeq) this.suggestions = worthSuggesting(q, found);
    }, 120);
  }

  private stopSuggesting() {
    clearTimeout(this.suggestTimer);
    this.suggestSeq++;
    this.suggestions = [];
  }

  /** A suggestion was picked: search for it. */
  pick(s: string, sources?: Sources) {
    this.query = s;
    sessionStorage.setItem("sono.discover.q", s);
    this.submit(sources);
  }

  get searching() {
    return !!this.update && !this.update.done;
  }

  /** Something may still turn up. */
  get looking() {
    return this.searching || this.extrasLeft > 0;
  }

  /** The same search once more, after a place couldn't be reached. */
  retry() {
    this.run(false, this.lastSources);
  }

  /** Every key press: search once typing pauses. */
  type(q: string, sources?: Sources) {
    this.query = q;
    this.page = null;
    sessionStorage.setItem("sono.discover.q", q);
    clearTimeout(this.timer);
    clearTimeout(this.saveTimer);
    this.suggest(q, sources);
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
    this.stopSuggesting();
    this.page = null;
    this.run(false, sources);
    this.remember({ kind: "query", text: this.query.trim() });
  }

  run(typing: boolean, sources?: Sources) {
    const q = this.query.trim();
    if (!q) return;
    const seq = ++this.seq;
    this.lastSources = sources;
    app.run(webapi.searchLive(seq, q, sources, typing, web.tasteWords));
    this.extrasLeft = 0;
    const also = <T>(asking: Promise<T>, show: (x: T) => void) => {
      this.extrasLeft++;
      asking.then((x) => { if (seq === this.seq) show(x); }).catch(() => {}).finally(() => { if (seq === this.seq) this.extrasLeft--; });
    };
    if (this.leftOn?.q !== q && !net.offlineMode) also(webapi.lasting(q), (x) => (this.leftOn = { q, ...x }));
    if (this.more?.q !== q && sources?.ytm !== false && !net.offlineMode) also(webapi.extras(q), (x) => (this.more = { q, ...x }));
    if (this.asked?.q !== q) also(webapi.albums(q), (albums) => (this.asked = { q, albums }));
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
   *  `whole`: the list plays on in its order (an album, an artist's songs, Play all).
   *  `any`: the list was asked for, not song `i`: one that can't play is skipped. */
  playSong(list: WebTrack[], i: number, whole = false, any = false) {
    const t = list[i];
    if (t) this.remember({ kind: "song", text: t.title, track: t });
    const [songs, at] = whole ? [list, i] : this.alone(list, i);
    app.apply(webapi.play(songs, at, any));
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
    if (this.page?.kind === "album" && this.page.back) {
      this.page = this.page.back;
      return;
    }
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
    if (this.page?.kind !== "artist" || this.page.artist.name !== a.name) return;
    this.page = { ...page, artist: tracks?.length ? who : a, tracks: tracks ?? [], failed: !tracks, filling: !!tracks };
    // (kept by reference: an album opened from here comes back to it, filled in meanwhile)
    const shown = this.page as Extract<Page, { kind: "artist" }>;
    if (!tracks) return;
    const albums = await webapi.artistAlbums(who.name, who.id).catch(() => []);
    shown.albums = albums;
    const all = albums.length ? await webapi.artistSongs(who.name, who.id, tracks, albums).catch(() => null) : null;
    if (all?.length) shown.tracks = all;
    shown.filling = false;
  }

  /** A public playlist's page: the names of its songs. */
  async openPlaylist(list: PlaylistHit) {
    this.page = { kind: "playlist", list, tracks: null };
    const opened = this.page;
    const tracks = await webapi.listed(list.id).catch(() => null);
    if (this.page === opened) this.page = { kind: "playlist", list, tracks: tracks ?? [], failed: !tracks };
  }

  /** The station or playlist whose songs are being fetched to play. */
  fetching = $state<Station | Mix | Blend | null>(null);

  private songsOf(m: Station | Mix | Blend) {
    return "id" in m ? webapi.mix(m.id) : "artists" in m ? webapi.blend(m) : webapi.station(m);
  }

  /** A station's or a playlist's page, with its songs. */
  async openMix(of: Station | Mix | Blend) {
    this.page = { kind: "mix", of, tracks: null };
    const opened = this.page;
    const tracks = await this.songsOf(of).catch(() => null);
    if (this.page === opened) this.page = { kind: "mix", of, tracks: tracks ?? [], failed: !tracks?.length };
  }

  /** Play it from the start without opening it. */
  async playMix(of: Station | Mix | Blend) {
    await this.playSoon(of, () => this.songsOf(of));
  }

  /** Play an artist's songs without opening their page. */
  async playArtist(a: ArtistHit) {
    const of = { song: null, artist: a, with: [] };
    await this.playSoon(of, () => webapi.artist(a.name, a.id));
  }

  /** The last thing tapped is what plays: a slower one before it is forgotten. */
  private async playSoon(of: Station | Mix | Blend, ask: () => Promise<WebTrack[]>) {
    this.fetching = of;
    const mine = this.fetching;
    const tracks = await app.run(ask());
    if (this.fetching !== mine) return;
    this.fetching = null;
    if (tracks?.length) app.apply(webapi.play(tracks, 0, true));
    else if (tracks) app.say("No songs came up for this just now");
  }

  /** A station and playlists with the artist at the top of the results, and for whom. */
  featured = $state<{ name: string; home: Home | null } | null>(null);
  async loadFeatured(a: ArtistHit) {
    if (this.featured?.name === a.name) return;
    this.featured = { name: a.name, home: null };
    const home = await webapi.featuring(a.name, a.id).catch(() => null);
    if (this.featured?.name === a.name) this.featured = home ? { name: a.name, home } : null;
  }

  /** The search found some of the album's songs: get them all. One place's list shows at
   *  once, then the one all the places agree on. When both fail or take too long, the songs
   *  the search found are shown, and the page says so. */
  async openAlbum(al: AlbumHit) {
    this.page = { kind: "album", album: al, tracks: null, back: this.page?.kind === "artist" ? this.page : undefined };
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

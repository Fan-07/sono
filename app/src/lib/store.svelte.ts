// App-wide state, shared by every screen. Svelte 5 runes keep it reactive.
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { plain, readingTime } from "./plain";
import { savedTheme, type ThemeChoice } from "./theme";
import { api, asFail, type CipherInfo, type Edited, type Frame, type LibraryView, type Status, type UpdateInfo } from "./api";
import { later, putOff } from "./updates";
import { skin } from "./skin.svelte";
import { buzz, phone, AUDIO_EXTENSIONS } from "./platform";
import { standalone } from "./standalone";
import { open } from "@tauri-apps/plugin-dialog";
import { webapi, type WebTrack } from "./webapi";
import { net } from "./net.svelte";
import { forgetCovers, moveCover } from "./Cover.svelte";

export type Screen = "listen" | "library" | "discover" | "cipher" | "themes" | "settings";
export type { ThemeChoice };

const emptyStatus: Status = {
  track: null, position: 0, duration: 0, playing: false, volume: 0.8, speed: 1,
  shuffle: false, repeat: "off", index: 0, count: 0, loading: false, up_next: [], hidden: null,
};

/** How often Sono looks for a new version while it's open (and at most, between starts). */
const UPDATE_EVERY = 3 * 60 * 60 * 1000;
const UPDATE_LATER = "sono.updates.later";

class App {
  screen = $state<Screen>(skin.home);
  status = $state<Status>(emptyStatus);
  /** Spectrum and position, updated ~60 times a second while playing. */
  frame = $state.raw<Frame>({ bands: [], peaks: [], position: 0, playing: false });
  library = $state<LibraryView>({ folders: [], albums: [], tracks: [] });
  libraryBusy = $state(false);
  theme = $state<ThemeChoice>(savedTheme(localStorage.getItem("sono.theme")));
  systemDark = $state(true);
  toast = $state<{ text: string; id: number; bad?: boolean; act?: { label: string; run: () => void } } | null>(null);
  /** The "Play next / Add to queue" menu, when it's open. */
  menu = $state<{ x: number; y: number; ids: string[]; album?: string } | null>(null);
  /** A file handed to the Cipher screen (from drag and drop, a menu, or after hiding). */
  cipherRequest = $state<{ path: string; mode: "reveal" | "hide" | "auto"; id: number } | null>(null);
  /** An online song being fetched for Cipher; then it's handed over like a file. */
  cipherFetching = $state<{ t: WebTrack; mode: "reveal" | "hide"; id: number } | null>(null);
  /** Why the last online song didn't make it to Cipher. */
  cipherFetchError = $state<{ t: WebTrack; message: string } | null>(null);
  cipherMode = $state<"reveal" | "hide">("reveal");
  /** The file open in Reveal, kept while switching screens. */
  cipher = $state<CipherInfo | null>(null);
  /** A newer Sono, when one was found and not skipped: Settings offers it, with a dot on the rail. */
  update = $state<UpdateInfo | null>(null);
  /** Whether the corner card about it is showing. */
  updateCard = $state(false);
  private updateCheckedAt = 0;
  /** Installing an update right now. */
  updating = $state(false);
  /** The version that just got installed; Sono needs a restart to run it. */
  updated = $state<string | null>(null);
  /** Whether Sono looks for a new version by itself (once a day, at start). */
  autoUpdateCheck = $state(localStorage.getItem("sono.updates") !== "off");

  /** The fullscreen visualizer is open. It lives above everything (see App.svelte), and the
   *  rest of the window is hidden under it, so a see-through theme never shows a second
   *  visualizer (or anything else) behind it. */
  fullscreenVis = $state(false);

  /** What Library is showing. */
  libraryTab = $state<"albums" | "songs" | "playlists" | "downloads">(skin.s.layout.library);

  /** What Library should search for when it opens next (an artist tapped in the player). */
  librarySearch = "";
  /** An album Library should open on, by id. */
  libraryAlbum = "";

  /** Which part of the Themes screen to scroll to when it opens (e.g. "visualizer"). */
  themesFocus = $state<string | null>(null);

  /** Open a file or an online song in Cipher, to look inside it or hide a message in it. */
  /** Online songs come from the same cache they play from, so nothing lands in the library. */
  async openInCipher(what: { path: string } | { web: WebTrack }, mode: "reveal" | "hide") {
    this.menu = null;
    this.screen = "cipher";
    this.cipherMode = mode;
    this.cipherFetchError = null;
    const id = Date.now();
    if ("path" in what) {
      this.cipherFetching = null;
      this.cipherRequest = { path: what.path, mode, id };
      return;
    }
    const t = what.web;
    this.cipherFetching = { t, mode, id };
    try {
      const path = await webapi.cipherFetch(t, mode === "hide");
      if (this.cipherFetching?.id === id) this.cipherRequest = { path, mode, id };
    } catch (e) {
      if (this.cipherFetching?.id === id) this.cipherFetchError = { t, message: asFail(e).message };
    } finally {
      if (this.cipherFetching?.id === id) this.cipherFetching = null;
    }
  }

  /** Light or dark from Settings alone (System/Light/Dark). */
  get settingsDark() {
    return this.theme === "dark" || (this.theme === "system" && this.systemDark);
  }

  /** Dark mode in effect: a preset theme can insist on one, otherwise Settings decides. */
  get dark() {
    const m = skin.mode;
    return m ? m === "dark" : this.settingsDark;
  }

  /** The way back from a screen that isn't in the bar. */
  back() {
    const b = skin.bar;
    if (this.screen === "themes" && !(b.shown && b.themes)) this.screen = "settings";
    else this.screen = skin.home;
  }

  /** Search: Discover when online, Library when offline or Discover is hidden. */
  search() {
    const online = !net.offlineMode && skin.bar.tabs.includes("discover");
    this.screen = online ? "discover" : "library";
    setTimeout(() => document.querySelector<HTMLInputElement>(online ? "form[role=search] input" : ".lib .search input")?.focus(), 60);
  }

  /** Library, with one of its albums open. */
  showAlbum(id: string) {
    this.libraryAlbum = id;
    this.libraryTab = "albums";
    this.screen = "library";
  }

  /** The small "You're offline" note at the top. Closing it lasts until the next time. */
  offlineNote = $state(localStorage.getItem("sono.offlineNote") !== "closed");
  closeOfflineNote() {
    this.offlineNote = false;
    localStorage.setItem("sono.offlineNote", "closed");
  }

  /** Offline mode, from Settings or the button at the top. Turning it on opens Library; the
   *  backend pauses the music, or stops it (and says so) when the song isn't downloaded. */
  async setOfflineMode(on: boolean) {
    if (on === net.offlineMode) return;
    if (on) {
      this.offlineNote = true;
      localStorage.removeItem("sono.offlineNote");
      // (net takes the online parts of the screen away at once. Don't set net.offlineMode here:
      // then it would think it's done, and never tell the backend)
      this.updateCard = false;
      this.update = null;
      this.cipherFetching = null;
      this.cipherFetchError = null;
      this.fullscreenVis = false;
      this.screen = "library";
    }
    const ok = await this.run(net.setOfflineMode(on).then(() => true));
    if (!ok) return;
    if (!on) this.say(net.online ? "Online again" : "Offline mode is off, but there's no internet right now");
    else if (!skin.offlineButton && !this.toast) this.say("Offline mode is on"); // (otherwise the note says it, or that a song stopped)
  }

  /** Open the Themes screen, optionally at one section ("visualizer", "css", ...). */
  openThemes(section?: string) {
    this.fullscreenVis = false;
    this.themesFocus = section ?? null;
    this.screen = "themes";
  }

  async init() {
    net.init();
    // back online: look for an update if one's due (the check at start may have missed)
    net.onBack(() => this.checkForUpdate(false, !this.updateCheckedAt));
    const mq = matchMedia("(prefers-color-scheme: dark)");
    this.systemDark = mq.matches;
    mq.addEventListener("change", (e) => (this.systemDark = e.matches));
    try {
      const w = getCurrentWindow();
      const t = await w.theme();
      if (t) this.systemDark = t === "dark";
      await w.onThemeChanged(({ payload }) => (this.systemDark = payload === "dark"));
    } catch {
      /* not every platform reports a theme; the media query covers it */
    }
    await listen<Frame>("sono://frame", (e) => {
      this.frame = e.payload;
    });
    await listen<Status>("sono://status", (e) => {
      this.status = e.payload;
    });
    await listen<string>("sono://toast", (e) => (plain(e.payload) === e.payload ? this.say(e.payload) : this.oops(e.payload)));
    await listen("sono://library", () => api.libraryGet().then((l) => ((this.library = l), forgetCovers(l.albums.map((a) => a.id)))).catch(() => {}));
    await listen<string>("sono://menu", (e) => this.menuAction(e.payload));
    if (!this.blend) await this.run(api.setBlend(false));
    if (!this.similar) await this.run(api.setSimilar(false));
    const saved = localStorage.getItem("sono.volume");
    if (saved !== null && Number.isFinite(Number(saved))) await this.run(api.setVolume(Number(saved)));
    this.status = await api.status();
    this.library = await api.libraryGet();
    if (phone && standalone) {
      // songs put on the phone (or taken off it) since last time
      const look = () => api.phoneMusic(false).then((v) => v && (this.library = v)).catch(() => {});
      look();
      document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && !this.libraryBusy && look());
    }
    // look for a new version a little after start, so it never slows opening the window,
    // then every few hours while Sono stays open
    setTimeout(() => this.checkForUpdate(false, true), 2500);
    // phones keep Sono asleep in the background for days, where the timer below doesn't run
    document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && this.checkForUpdate(false));
    setInterval(() => this.checkForUpdate(false), UPDATE_EVERY);
  }

  /**
   * Asks GitHub whether a newer Sono is out. On its own (manual = false) it does this each time
   * Sono opens and then every few hours, and stays quiet about versions the person chose to
   * skip. Never throws.
   */
  async checkForUpdate(manual: boolean, opening = false): Promise<UpdateInfo | null> {
    if (!manual) {
      if (!this.autoUpdateCheck || !net.online || net.offlineMode) return null;
      // always at opening: this used to wait hours here too, so an update that was found and then
      // lost by closing Sono didn't show again
      if (!opening && Date.now() - this.updateCheckedAt < UPDATE_EVERY - 60_000) return null;
    }
    try {
      const info = await api.updateCheck();
      this.updateCheckedAt = Date.now();
      const skipped = localStorage.getItem("sono.updates.skip") === info.latest;
      if (info.newer && (manual || !skipped)) {
        // a check from Settings shows the answer there; only a check on its own pops up
        if (!manual && !putOff(localStorage.getItem(UPDATE_LATER), info.latest)) this.updateCard = true;
        this.update = info;
      }
      return info;
    } catch (e) {
      const f = asFail(e);
      if (f.code === "offline") net.set(false);
      if (manual) this.say(f.code === "offline" ? "You're offline, so Sono can't look for updates right now" : f.message);
      return null;
    }
  }

  /** "Later": the pop-up stays away for a day. Settings and its red dot still offer the update. */
  laterUpdate() {
    if (this.update) localStorage.setItem(UPDATE_LATER, later(this.update.latest));
    this.updateCard = false;
  }

  /** Don't bring this version up again (a newer one still will be). */
  skipUpdate() {
    if (this.update) localStorage.setItem("sono.updates.skip", this.update.latest);
    this.update = null;
    this.updateCard = false;
  }

  /**
   * Installs the update. Linux: Sono runs the installer itself (a password pop-up may ask
   * first), then offers a restart. Windows: the installer opens and takes it from there.
   */
  async installUpdate() {
    const u = this.update;
    if (!u || this.updating) return;
    this.updating = true;
    try {
      await api.updateInstall(u.latest);
      if (phone) {
        this.say("Your browser is downloading the new Sono. Open it when it's done to update.");
      } else if (u.command) {
        this.updated = u.latest;
      } else {
        this.say("The installer is open. Follow it and Sono updates itself.");
      }
      this.update = null;
      this.updateCard = false;
    } catch (e) {
      this.oops(asFail(e).message);
    } finally {
      this.updating = false;
    }
  }

  /** Add music to the library: a folder on computers, songs picked one by one on phones
   *  (they're copied into Sono, because phones don't let apps read folders). */
  /** Sono Offline on a phone: show the music that's already on it, where it is. */
  async showPhoneMusic() {
    this.libraryBusy = true;
    const v = await this.run(api.phoneMusic(true));
    this.libraryBusy = false;
    if (!v) return;
    this.library = v;
    const n = v.tracks.length;
    this.say(n ? `${n} ${n === 1 ? "song" : "songs"} from your phone` : "There's no music on this phone yet");
  }

  /** Add to the library: the phone's own music, or files picked by hand (`pick`), or a folder. */
  async addMusic(pick = false) {
    if (phone && standalone && !pick) return this.showPhoneMusic();
    if (phone) {
      const picked = await open({ multiple: true, title: "Add songs", filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }] });
      if (picked && picked.length) {
        await this.withLibrary(api.libraryImport(picked));
        this.say(`Added ${picked.length} song${picked.length === 1 ? "" : "s"}`);
      }
      return;
    }
    const dir = await open({ directory: true, title: "Add a music folder" });
    if (typeof dir === "string") await this.withLibrary(api.libraryAddFolder(dir));
  }

  setAutoUpdateCheck(on: boolean) {
    this.autoUpdateCheck = on;
    localStorage.setItem("sono.updates", on ? "on" : "off");
  }

  /** Whether a song that ends runs smoothly into the next. */
  blend = $state(localStorage.getItem("sono.blend") !== "off");
  setBlend(on: boolean) {
    this.blend = on;
    localStorage.setItem("sono.blend", on ? "on" : "off");
    this.run(api.setBlend(on));
  }

  /** Whether songs that go with the last one play when the queue ends. */
  similar = $state(localStorage.getItem("sono.similar") !== "off");
  setSimilar(on: boolean) {
    this.similar = on;
    localStorage.setItem("sono.similar", on ? "on" : "off");
    this.apply(api.setSimilar(on));
  }

  /** The "Something different" button: looking for a song of another kind. */
  finding = $state(false);
  async playDifferent() {
    if (this.finding || !this.status.track) return;
    this.finding = true;
    await this.apply(api.playDifferent());
    this.finding = false;
  }

  /** Change the volume and remember it for next time. Any change by hand (slider, arrow
   *  keys) ends a mute, so the mute button never "unmutes" to an old volume. */
  setVolume(v: number, muting = false) {
    if (!muting) this.mutedFrom = null;
    this.status = { ...this.status, volume: v };
    localStorage.setItem("sono.volume", String(v));
    this.run(api.setVolume(v));
  }

  /** The volume to go back to when unmuting; null while not muted. */
  mutedFrom = $state<number | null>(null);

  toggleMute() {
    if (this.mutedFrom !== null) {
      const back = this.mutedFrom;
      this.mutedFrom = null;
      this.setVolume(back);
    } else {
      this.mutedFrom = this.status.volume || 0.8;
      this.setVolume(0, true);
    }
  }

  /** Play faster or slower (0.1x to 10x). Lasts until Sono closes. */
  setSpeed(v: number) {
    const speed = Math.min(10, Math.max(0.1, v));
    this.status = { ...this.status, speed };
    this.run(api.setSpeed(speed));
  }

  /** The Mac menu bar's Controls menu: the same as the buttons and keys in the window. */
  menuAction(action: string) {
    const v = this.status.volume;
    if (action === "toggle") {
      if (this.status.track) this.apply(api.toggle());
    } else if (action === "next") this.skip(1);
    else if (action === "prev") this.skip(-1);
    else if (action === "louder") this.setVolume(Math.min(1, Math.round((v + 0.05) * 100) / 100));
    else if (action === "quieter") this.setVolume(Math.max(0, Math.round((v - 0.05) * 100) / 100));
    else if (action === "mute") this.toggleMute();
    else if (action === "settings") this.screen = "settings";
    else if (action === "shuffle") {
      if (this.status.track) this.apply(api.setShuffle(!this.status.shuffle));
    } else if (action === "repeat") {
      const next = { off: "all", all: "one", one: "off" } as const;
      this.apply(api.setRepeat(next[this.status.repeat]));
    } else if (action === "nowplaying") this.screen = "listen";
    else if (action === "search") this.search();
  }

  /** Next / previous song. Shows "loading" straight away, since opening a song can take a moment. */
  /** Which way the last skip went, so the next song's name slides in from the right side. */
  skipped: 1 | -1 = 1;

  skip(dir: 1 | -1) {
    if (!this.status.track) return;
    this.skipped = dir;
    setTimeout(() => (this.skipped = 1), 4000);
    // the first song only starts over
    if (dir === 1 || this.status.index > 0) this.status = { ...this.status, loading: true };
    return this.apply(dir === 1 ? api.next() : api.prev()).finally(() => {
      if (this.status.loading) this.run(api.status()).then((s) => s && (this.status = s));
    });
  }

  setTheme(t: ThemeChoice) {
    this.theme = t;
    localStorage.setItem("sono.theme", t);
  }

  openMenu(e: MouseEvent, ids: string[], album?: string) {
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "contextmenu") buzz(); // a long-press on a phone
    // from a keyboard-activated button there's no pointer position; use the button's corner
    let { clientX: x, clientY: y } = e;
    if (!x && !y && e.currentTarget instanceof HTMLElement) {
      const r = e.currentTarget.getBoundingClientRect();
      x = r.right;
      y = r.bottom;
    }
    this.menu = { x, y, ids, album };
  }

  async enqueue(ids: string[], next: boolean) {
    this.menu = null;
    if (!ids.length) return;
    const wasEmpty = !this.status.track;
    const s = await this.run(api.queueAdd(ids, next));
    if (!s) return;
    this.status = s;
    if (!wasEmpty) this.say(next ? (ids.length === 1 ? "Playing next" : `${ids.length} songs playing next`) : ids.length === 1 ? "Added to queue" : `${ids.length} songs added to queue`);
  }

  /** Say something at the bottom of the screen, with a button if there's one thing to do. */
  say(text: string, act?: { label: string; run: () => void }, bad = false) {
    const id = Date.now();
    this.toast = { text, id, act, bad };
    setTimeout(() => {
      if (this.toast?.id === id) this.toast = null;
    }, readingTime(text, !!act));
  }

  /** Say that something didn't work, in plain words. */
  oops(error: string) {
    this.say(plain(error), undefined, true);
  }

  /** Songs' files were changed: show it, and say so (or say what went wrong). */
  edited(r: Edited, said: string, act?: { label: string; run: () => void }) {
    // an album that only got another name keeps its picture on screen
    const was = new Map(this.library.tracks.map((t) => [t.id, t.album_id]));
    const before = new Set(this.library.albums.map((a) => a.id));
    for (const a of r.library.albums) if (!before.has(a.id) && !r.merged && was.get(a.tracks[0])) moveCover(was.get(a.tracks[0])!, a.id);
    this.library = r.library;
    if (!r.failed.length) this.say(said, act);
    else {
      const [title, why] = r.failed[0];
      this.say(r.failed.length === 1 ? `“${title}” couldn't be changed: ${plain(why)}` : `${r.failed.length} songs couldn't be changed. “${title}”: ${plain(why)}`, act);
    }
  }

  /** Put these albums' songs into another one. */
  async merge(from: string[], into: string): Promise<boolean> {
    const to = this.library.albums.find((a) => a.id === into);
    const r = await this.run(api.libraryMergeAlbums(from, into));
    if (!r || !to) return false;
    moveCover(from[0], into); // (if it had none)
    forgetCovers(from);
    this.edited(r, `${r.done} ${r.done === 1 ? "song" : "songs"} moved into “${to.title}”`, r.merged ? { label: "Undo", run: () => this.unmerge(r.merged!) } : undefined);
    return true;
  }

  async unmerge(id: string) {
    const r = await this.run(api.libraryUnmerge(id));
    if (!r) return;
    const now = new Set(this.library.albums.map((a) => a.id));
    forgetCovers(r.library.albums.map((a) => a.id).filter((x) => !now.has(x)));
    this.library = r.library;
    this.say(r.failed.length ? `${r.failed.length} ${r.failed.length === 1 ? "song" : "songs"} couldn't be put back: ${plain(r.failed[0][1])}` : "Undone: the albums are separate again");
  }

  /** Run a backend call; show its error as a toast instead of throwing. */
  async run<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      return await p;
    } catch (e) {
      const f = asFail(e);
      if (f.code === "offline") {
        net.set(false);
        // one "you're offline" is plenty, however many things tried the web just now (and
        // Discover says it on screen already)
        if (this.screen === "discover" || Date.now() - this.saidOffline < 30_000) return undefined;
        this.saidOffline = Date.now();
      }
      // offline mode was picked on purpose: nothing Sono does by itself needs to bring it up
      if (f.code === "offline-mode" && Date.now() - this.saidOffline < 5_000) return undefined;
      if (f.code === "offline-mode") this.saidOffline = Date.now();
      this.oops(f.message);
      return undefined;
    }
  }
  private saidOffline = 0;

  async apply(p: Promise<Status>) {
    const s = await this.run(p);
    if (s) this.status = s;
  }

  async withLibrary(p: Promise<LibraryView>) {
    this.libraryBusy = true;
    const v = await this.run(p);
    if (v) this.library = v;
    this.libraryBusy = false;
    return !!v;
  }
}

export const app = new App();

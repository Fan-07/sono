// App-wide state, shared by every screen. Svelte 5 runes keep it reactive.
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, asFail, type CipherInfo, type Frame, type LibraryView, type Status } from "./api";

export type Screen = "listen" | "library" | "cipher" | "settings";
export type ThemeChoice = "system" | "light" | "dark";

const emptyStatus: Status = {
  track: null, position: 0, duration: 0, playing: false, volume: 0.8,
  shuffle: false, repeat: "off", index: 0, count: 0, loading: false, up_next: [], hidden: null,
};

class App {
  screen = $state<Screen>("listen");
  status = $state<Status>(emptyStatus);
  /** Spectrum and position, updated ~60 times a second while playing. */
  frame = $state.raw<Frame>({ bands: [], peaks: [], position: 0, playing: false });
  library = $state<LibraryView>({ folders: [], albums: [], tracks: [] });
  libraryBusy = $state(false);
  theme = $state<ThemeChoice>((localStorage.getItem("sono.theme") as ThemeChoice) ?? "system");
  systemDark = $state(true);
  toast = $state<{ text: string; id: number } | null>(null);
  /** The "Play next / Add to queue" menu, when it's open. */
  menu = $state<{ x: number; y: number; ids: string[] } | null>(null);
  /** A file handed to the Cipher screen (from drag and drop, or after hiding). */
  cipherRequest = $state<{ path: string; mode: "reveal" | "hide" | "auto"; id: number } | null>(null);
  cipherMode = $state<"reveal" | "hide">("reveal");
  /** The file open in Reveal, kept while switching screens. */
  cipher = $state<CipherInfo | null>(null);

  get dark() {
    return this.theme === "dark" || (this.theme === "system" && this.systemDark);
  }

  async init() {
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
    await listen<string>("sono://toast", (e) => this.say(e.payload));
    const saved = localStorage.getItem("sono.volume");
    if (saved !== null && Number.isFinite(Number(saved))) await this.run(api.setVolume(Number(saved)));
    this.status = await api.status();
    this.library = await api.libraryGet();
  }

  /** Change the volume and remember it for next time. */
  setVolume(v: number) {
    this.status = { ...this.status, volume: v };
    localStorage.setItem("sono.volume", String(v));
    this.run(api.setVolume(v));
  }

  setTheme(t: ThemeChoice) {
    this.theme = t;
    localStorage.setItem("sono.theme", t);
  }

  openMenu(e: MouseEvent, ids: string[]) {
    e.preventDefault();
    e.stopPropagation();
    // from a keyboard-activated button there's no pointer position; use the button's corner
    let { clientX: x, clientY: y } = e;
    if (!x && !y && e.currentTarget instanceof HTMLElement) {
      const r = e.currentTarget.getBoundingClientRect();
      x = r.right;
      y = r.bottom;
    }
    this.menu = { x, y, ids };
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

  say(text: string) {
    const id = Date.now();
    this.toast = { text, id };
    setTimeout(() => {
      if (this.toast?.id === id) this.toast = null;
    }, 3200);
  }

  /** Run a backend call; show its error as a toast instead of throwing. */
  async run<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      return await p;
    } catch (e) {
      this.say(asFail(e).message);
      return undefined;
    }
  }

  async apply(p: Promise<Status>) {
    const s = await this.run(p);
    if (s) this.status = s;
  }

  async withLibrary(p: Promise<LibraryView>) {
    this.libraryBusy = true;
    const v = await this.run(p);
    if (v) this.library = v;
    this.libraryBusy = false;
  }
}

export const app = new App();

// What's on screen and where: which buttons show, what the tabs are called, where Sono
// opens. Plain functions, so they're easy to test; the settings themselves live in
// skin.svelte.ts and the switches in Themes.
import { phone } from "./platform";
import { standalone } from "./standalone";

export type TabId = "listen" | "library" | "discover" | "cipher";
export type BarId = TabId | "themes" | "settings";

export type Layout = {
  /** Buttons taken away, by id (see BUTTONS). Everything not in here shows. */
  hidden: string[];
  /** The screen Sono opens on. */
  start: TabId;
  /** Your own names for the tabs. */
  names: Partial<Record<BarId, string>>;
  /** The words under the tab icons. */
  labels: boolean;
  /** joined: the bars and the page are one surface. card: the page is a rounded card.
   *  auto: joined on phones, a card on computers. */
  edges: "auto" | "joined" | "card";
  /** How round corners are: 0 = square, 1 = as Sono comes. */
  corners: number;
  /** How big album and playlist covers are in their grids: 1 = as Sono comes. */
  covers: number;
  /** What Library shows first. */
  library: "albums" | "songs";
};

export type PlayerLook = {
  /** round: Sono's own. spotify: laid out like Spotify's player. pill: the wide button. */
  buttons: "round" | "spotify" | "pill";
  /** The wiggly line, or a thin straight one with the times under it. */
  progress: "wave" | "line";
  /** What fills Listen. */
  stage: "visualizer" | "cover";
};

/** What Sono Offline doesn't have at all: not hidden, gone. (Songs show up in it by themselves,
 *  so there's no Add button either.) */
const GONE = new Set<string>(standalone ? ["discover", "cipher", "menu-cipher", "lib-add", "download", "go-offline"] : []);
/** Whether this Sono has a button in the first place (ids below). */
export const exists = (id: string) => !GONE.has(id);

export const TABS: { id: TabId; label: string; icon: string }[] = ([
  { id: "listen", label: "Listen", icon: "listen" },
  { id: "library", label: "Library", icon: "library" },
  { id: "discover", label: "Discover", icon: "globe" },
  { id: "cipher", label: "Cipher", icon: "cipher" },
] as { id: TabId; label: string; icon: string }[]).filter((t) => exists(t.id));

export type Button = { id: string; label: string; icon: string };

/** Every button that can be taken away, by where it is. */
export const BUTTONS: { where: string; hint: string; items: Button[] }[] = [
  {
    where: "Tabs",
    hint: "With one tab left, the bar goes away too",
    items: [...TABS, { id: "themes", label: "Themes", icon: "themes" }, { id: "settings", label: "Settings", icon: "gear" }],
  },
  {
    where: "Player",
    hint: "On the Listen screen",
    items: [
      { id: "shuffle", label: "Shuffle", icon: "shuffle" },
      { id: "prev", label: "Previous", icon: "prev" },
      { id: "next", label: "Next", icon: "next" },
      { id: "repeat", label: "Repeat", icon: "repeat" },
      { id: "volume", label: "Volume", icon: "volume" },
      { id: "like", label: "Like", icon: "heart" },
      { id: "download", label: "Download", icon: "save" },
      { id: "sleep", label: "Sleep timer", icon: "moon" },
      { id: "lyrics", label: "Lyrics", icon: "lyrics" },
      { id: "fullscreen", label: "Fullscreen", icon: "expand" },
      { id: "queue", label: "Up next and speed", icon: "queue" },
      { id: "different", label: "Something different", icon: "dice" },
    ],
  },
  {
    where: "Song bar",
    hint: "The small player at the bottom",
    items: [
      { id: "mini-like", label: "Like", icon: "heart" },
      { id: "mini-prev", label: "Previous", icon: "prev" },
      { id: "mini-next", label: "Next", icon: "next" },
      { id: "mini-volume", label: "Volume", icon: "volume" },
    ],
  },
  {
    where: "Library",
    hint: "The top of your library",
    items: [
      { id: "lib-search", label: "Search", icon: "search" },
      { id: "lib-add", label: "Add music", icon: "plus" },
      { id: "lib-select", label: "Select songs", icon: "select" },
      { id: "lib-gear", label: "Settings", icon: "gear" },
    ].filter((b) => exists(b.id)),
  },
  {
    where: "Song menu",
    hint: "The ⋯ next to a song",
    items: [
      { id: "menu-like", label: "Like", icon: "heart" },
      { id: "menu-playlist", label: "Add to playlist", icon: "playlist-add" },
      { id: "menu-edit", label: "Rename and edit info", icon: "edit" },
      { id: "menu-merge", label: "Merge albums", icon: "merge" },
      { id: "menu-cipher", label: "Hidden messages", icon: "eye" },
    ].filter((b) => exists(b.id)),
  },
  {
    where: "Internet",
    hint: "At the top of Listen, Library and Discover",
    items: [{ id: "go-offline", label: "Go offline", icon: "offline" }].filter((b) => exists(b.id)),
  },
].filter((g) => g.items.length);

const KNOWN = new Set(BUTTONS.flatMap((g) => g.items.map((b) => b.id)));

/** How Sono comes. Sono Offline comes as "Just my library". */
export function defaultLayout(): Layout {
  return standalone ? justMyLibrary(phone).layout : plain();
}

function plain(): Layout {
  return { hidden: [], start: "listen", names: {}, labels: true, edges: "auto", corners: 1, covers: 1, library: "albums" };
}

export function defaultPlayer(): PlayerLook {
  return standalone ? justMyLibrary(phone).player : { buttons: "round", progress: "wave", stage: "visualizer" };
}

/** Saved settings, with anything missing or damaged put right. */
export function readLayout(saved: unknown): Layout {
  const d = defaultLayout();
  const s = (saved && typeof saved === "object" ? saved : {}) as Partial<Layout>;
  const num = (v: unknown, fallback: number, lo: number, hi: number) => (typeof v === "number" && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : fallback);
  const names: Layout["names"] = {};
  for (const [k, v] of Object.entries(s.names ?? {})) if (KNOWN.has(k) && typeof v === "string" && v.trim()) names[k as BarId] = v;
  return {
    hidden: Array.isArray(s.hidden) ? s.hidden.filter((x) => KNOWN.has(x)) : d.hidden,
    // (Playlists was a tab of its own once; it's in Library now)
    start: (s.start as string) === "playlists" ? "library" : TABS.some((t) => t.id === s.start) ? s.start! : d.start,
    names,
    labels: s.labels ?? d.labels,
    edges: s.edges === "joined" || s.edges === "card" ? s.edges : "auto",
    corners: num(s.corners, d.corners, 0, 1.6),
    covers: num(s.covers, d.covers, 0.6, 1.8),
    library: s.library === "songs" ? "songs" : "albums",
  };
}

export type Bar = {
  tabs: TabId[];
  themes: boolean;
  settings: boolean;
  /** Whether there's a bar at all: with nowhere else to go, it's gone. */
  shown: boolean;
};

/** What's in the bar. There is always a way to Settings: when both its tab and the gear in
 *  Library would be out of reach, the tab stays. */
export function bar(l: Layout, offlineMode: boolean, narrow = false): Bar {
  const has = (id: string) => !l.hidden.includes(id);
  const tabs = TABS.map((t) => t.id).filter((id) => has(id) && !(offlineMode && (id === "discover" || id === "cipher")));
  const themes = has("themes") && !narrow; // (phones find Themes in Settings)
  const libraryInReach = tabs.includes("library") || !tabs.length;
  const settings = has("settings") || !libraryInReach;
  return { tabs, themes, settings, shown: tabs.length + Number(themes) + Number(settings) > 1 };
}

/** The gear at the top of Library: can go only while Settings is in the bar. */
export function gearShown(l: Layout, b: Bar): boolean {
  return !l.hidden.includes("lib-gear") || !(b.shown && b.settings);
}

/** The screen Sono opens on, and goes back to. */
export function home(l: Layout, b: Bar): TabId {
  return b.tabs.includes(l.start) ? l.start : (b.tabs[0] ?? "library");
}

/** Screens you can only leave with a back button, because they aren't in the bar. */
export function needsBack(screen: string, l: Layout, b: Bar): boolean {
  if (screen === home(l, b)) return false;
  if (!b.shown) return true;
  if (screen === "themes") return !b.themes;
  if (screen === "settings") return !b.settings;
  return !(b.tabs as string[]).includes(screen);
}

// ---- whole versions of Sono, one tap each ----

export type Version = {
  id: string;
  name: string;
  hint: string;
  /** The same thing in short words, for the card. */
  points: string[];
  layout: Layout;
  player: PlayerLook;
  offline: boolean;
};

/** Your music and nothing else: opens on your library, no other tabs, no internet. */
export function justMyLibrary(phone: boolean): Version {
  return {
    id: "library",
    name: "Just my library",
    hint: "Opens straight on your music. No Cipher, no Discover, no internet.",
    points: ["Opens on Library", "No tabs", "Offline mode", "One smooth screen", "Spotify-style player"],
    layout: {
      ...plain(),
      // (a phone has its own volume buttons)
      hidden: ["listen", "discover", "cipher", "themes", "settings", ...(phone ? ["volume"] : []), "menu-cipher"].filter(exists),
      start: "library",
      edges: "joined",
    },
    player: { buttons: "spotify", progress: "line", stage: "visualizer" },
    offline: true,
  };
}

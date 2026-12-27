// Sono's look, beyond light and dark: preset themes, a simple theme builder (colours,
// background picture, fonts, see-through window, little widgets), visualizer settings and
// custom CSS. Everything is kept in one object, saved to localStorage and turned into a
// <style> block on <html>, so any screen just keeps using the usual CSS variables.
//
// Other parts of the app read:
//   skin.vis        how the visualizer should look (see VisSettings)
//   skin.mode       "dark" | "light" when a preset forces one, otherwise null
//   skin.rev        goes up on every change, handy for "redraw now" effects
// and the CSS variables --vis-color, --vis-peak and --vis-off on :root.

import { bar, defaultLayout, defaultPlayer, gearShown, home, exists, justMyLibrary, readLayout, type Bar, type BarId, type Layout, type PlayerLook, type TabId, type Version } from "./layout";
import { standalone } from "./standalone";
import { net } from "./net.svelte";
import { phone } from "./platform";

export type Mode = "dark" | "light";

/** The four colours a theme is made of; everything else is worked out from them. */
export type Palette = {
  mode: Mode;
  background: string; // behind everything (the sidebar area)
  secondary: string; // panels and cards
  text: string;
  primary: string; // the accent: the red dot, the loudest peak, highlights
};

export type ColorKey = "primary" | "secondary" | "background" | "text";

export type VisStyle = "wave" | "dots" | "bars" | "line" | "mirror";

export type VisSettings = {
  style: VisStyle;
  /** Which generation of defaults these came from: 2 is when phones got the wave, 3 when computers did. */
  v: number;
  /** null = the theme's text colour (the wave: the cover's colours) */
  color: string | null;
  /** null = the theme's accent colour */
  peakColor: string | null;
  /** how many dots tall the display is (dots style), or how fine the bars are */
  rows: number;
  /** 1 = as is; higher makes quiet music look bigger */
  sensitivity: number;
  /** 0 = snappy, close to 1 = slow and floaty */
  smoothing: number;
  showPeaks: boolean;
  glow: boolean;
  fps: 30 | 60;
};

/** flow: lines rise past, words light up. one: a line at a time, huge. dots: flow in the dotted
 *  font. simple: just readable. */
export type LyricsStyle = "flow" | "one" | "dots" | "simple";

export type LyricsLook = {
  style: LyricsStyle;
  align: "left" | "center";
  size: number;
  /** null = white (or black) words with the cover's colour as their glow */
  color: string | null;
  /** words light up one after another instead of a line at a time */
  words: boolean;
  /** lines further away go out of focus */
  blur: boolean;
  /** fullscreen: the cover's colours drift behind the words */
  backdrop: boolean;
};

/** max: like lively, and things also float and breathe while nothing is happening. */
export type Motion = { v: number; style: "max" | "lively" | "calm" | "off" };

export type FontChoice = "inter" | "system" | "serif" | "mono" | "doto" | "custom" | "file";

export type Settings = {
  preset: string;
  /** Colours picked by hand, on top of the preset's. */
  colors: Partial<Record<ColorKey, string>>;
  background: {
    image: string | null; // data: URL
    name: string;
    dim: number; // 0..0.9
    blur: number; // px
    see: number; // how much the panels let the picture through, 0..0.9
  };
  font: {
    body: FontChoice;
    display: FontChoice;
    custom: string; // a font installed on the computer, by name
    file: { name: string; data: string } | null; // an uploaded font file
    zoom: number;
  };
  /** blur: Mac only, frost the desktop behind the see-through window */
  window: { opacity: number; blur: boolean };
  widgets: { clock: boolean; date: boolean; nowPlaying: boolean; miniVis: boolean };
  vis: VisSettings;
  lyrics: LyricsLook;
  css: { custom: string; folder: { name: string; css: string } | null; on: boolean };
  /** Which buttons show, tab names, start page, corners (see layout.ts). */
  layout: Layout;
  /** How the player's buttons and progress bar look. */
  player: PlayerLook;
  /** How much things move (`v`: which generation of defaults this came from, see readMotion). */
  motion: Motion;
  /** How things were before a whole version ("Just my library") was picked, to go back to. */
  before: { layout: Layout; player: PlayerLook; offline: boolean } | null;
};

export type Section = Exclude<keyof Settings, "preset" | "before"> | "preset";

export const BASE: Record<Mode, Palette> = {
  dark: { mode: "dark", background: "#000000", secondary: "#121212", text: "#ffffff", primary: "#ff3b30" },
  light: { mode: "light", background: "#ececec", secondary: "#f8f8f8", text: "#000000", primary: "#d71921" },
};

export type Preset = { id: string; name: string; palette: Palette | null };

export const PRESETS: Preset[] = [
  { id: "sono", name: "Sono", palette: null },
  { id: "midnight", name: "Midnight", palette: { mode: "dark", background: "#05070f", secondary: "#0f1526", text: "#e8ecff", primary: "#7c9cff" } },
  { id: "synth", name: "Synth", palette: { mode: "dark", background: "#0d0221", secondary: "#1b0b3b", text: "#f7e9ff", primary: "#ff2a6d" } },
  { id: "forest", name: "Forest", palette: { mode: "dark", background: "#080f0b", secondary: "#122019", text: "#e2efe5", primary: "#5fd38d" } },
  { id: "ocean", name: "Ocean", palette: { mode: "dark", background: "#02121c", secondary: "#0a2433", text: "#def3ff", primary: "#2ec4e6" } },
  { id: "amber", name: "Amber", palette: { mode: "dark", background: "#090600", secondary: "#151004", text: "#ffcf70", primary: "#ff8a00" } },
  { id: "paper", name: "Paper", palette: { mode: "light", background: "#e9e2d4", secondary: "#f8f4ec", text: "#2a2620", primary: "#c8553d" } },
  { id: "rose", name: "Rose", palette: { mode: "light", background: "#f3e4e8", secondary: "#fff7f9", text: "#3a1f27", primary: "#e0457b" } },
  { id: "lilac", name: "Lilac", palette: { mode: "light", background: "#e7e3f4", secondary: "#f8f6ff", text: "#24203a", primary: "#7a5cff" } },
  { id: "snow", name: "Snow", palette: { mode: "light", background: "#ffffff", secondary: "#f3f3f3", text: "#111111", primary: "#111111" } },
];

export const FONTS: { id: FontChoice; label: string }[] = [
  { id: "inter", label: "Inter" },
  { id: "doto", label: "Nothing dots" },
  { id: "system", label: "System" },
  { id: "serif", label: "Serif" },
  { id: "mono", label: "Mono" },
  { id: "custom", label: "By name" },
  { id: "file", label: "From file" },
];

export function defaults(): Settings {
  return {
    preset: "sono",
    colors: {},
    background: { image: null, name: "", dim: 0.35, blur: 0, see: 0.25 },
    font: { body: "inter", display: "doto", custom: "", file: null, zoom: 1 },
    window: { opacity: 1, blur: true },
    widgets: { clock: false, date: false, nowPlaying: false, miniVis: false },
    vis: { v: 3, style: "wave", color: null, peakColor: null, rows: 18, sensitivity: 1, smoothing: 0.2, showPeaks: true, glow: false, fps: 30 },
    lyrics: { style: "flow", align: "left", size: 1, color: null, words: true, blur: true, backdrop: true },
    css: { custom: "", folder: null, on: true },
    layout: defaultLayout(),
    player: defaultPlayer(),
    motion: { v: 2, style: "max" },
    before: null,
  };
}

const KEY = "sono.skin";

function load(): Settings {
  const d = defaults();
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return d;
    const s = JSON.parse(raw) as Partial<Settings>;
    // merge section by section so settings added in later versions get their defaults
    return {
      preset: typeof s.preset === "string" && PRESETS.some((p) => p.id === s.preset) ? s.preset : d.preset,
      colors: { ...d.colors, ...s.colors },
      background: { ...d.background, ...s.background },
      font: { ...d.font, ...s.font },
      window: { ...d.window, ...s.window },
      widgets: { ...d.widgets, ...s.widgets },
      vis: readVis(d.vis, s.vis),
      lyrics: { ...d.lyrics, ...s.lyrics },
      css: { ...d.css, ...s.css },
      layout: readLayout(s.layout),
      player: { ...d.player, ...s.player },
      motion: readMotion(d.motion, s.motion),
      before: s.before ? { layout: readLayout(s.before.layout), player: { ...d.player, ...s.before.player }, offline: !!s.before.offline } : null,
    };
  } catch {
    return d;
  }
}

/** The wave took over from Dots as the default: on phones first (2), then everywhere (3). Old
 *  settings can't say whether Dots was picked or just what Sono came with, so they move to the
 *  wave once, unless the visualizer was adjusted, which means its look was chosen. Dots is still
 *  in Themes, and stays when it's picked again. */
export function readVis(d: VisSettings, saved?: Partial<VisSettings>, onPhone = phone): VisSettings {
  const v = { ...d, ...saved };
  if (saved?.style === "dots") {
    const old = saved.v ?? 1;
    const touched = (Object.keys(d) as (keyof VisSettings)[]).some((k) => k !== "v" && k !== "style" && v[k] !== d[k]);
    if (onPhone ? old < 2 : old < 3 && !touched) v.style = "wave";
  }
  v.v = 3;
  return v;
}

/** Max became the default after Lively had been: settings saved before then move to it once.
 *  Calm and Off were picked on purpose and stay, and so does Lively when it's picked again. */
export function readMotion(d: Motion, saved?: Partial<Motion>): Motion {
  const m = { ...d, ...saved };
  if (saved && saved.v === undefined && m.style === "lively") m.style = "max";
  m.v = 2;
  return m;
}

// ---- colour helpers ----

type RGB = [number, number, number];

export function parseColor(c: string): RGB {
  let h = c.trim().replace(/^#/, "");
  if (h.length === 3) h = h.split("").map((x) => x + x).join("");
  const n = parseInt(h.slice(0, 6), 16);
  if (!/^[0-9a-f]{6}/i.test(h) || Number.isNaN(n)) return [128, 128, 128];
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hex([r, g, b]: RGB): string {
  return "#" + [r, g, b].map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, "0")).join("");
}

/** a + (b - a) * t, per channel */
export function mix(a: string, b: string, t: number): string {
  const x = parseColor(a);
  const y = parseColor(b);
  return hex([0, 1, 2].map((i) => x[i] + (y[i] - x[i]) * t) as RGB);
}

function rgba(c: string, alpha: number): string {
  const [r, g, b] = parseColor(c);
  return alpha >= 0.999 ? hex([r, g, b]) : `rgba(${r}, ${g}, ${b}, ${+alpha.toFixed(3)})`;
}

function luminance(c: string): number {
  const [r, g, b] = parseColor(c).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Black or white, whichever reads better on top of c. */
export function contrast(c: string): string {
  return luminance(c) > 0.4 ? "#000000" : "#ffffff";
}

/** The design tokens app.css uses, worked out from a palette. */
export function tokens(p: Palette, opacity = 1, see = 0): Record<string, string> {
  const dark = p.mode === "dark";
  const s = p.secondary;
  const t = p.text;
  // panels stay a bit more solid than the window itself, so text stays readable
  const panel = (0.35 + 0.65 * opacity) * (1 - see);
  return {
    "--bg": rgba(p.background, opacity),
    "--surface": rgba(s, panel),
    "--surface-2": rgba(dark ? mix(s, t, 0.045) : mix(s, "#ffffff", 0.7), Math.min(1, panel + 0.1)),
    "--surface-3": rgba(mix(s, t, dark ? 0.1 : 0.07), Math.min(1, panel + 0.15)),
    "--line": mix(s, t, 0.12),
    "--ink": t,
    "--ink-2": mix(t, s, 0.37),
    "--ink-3": mix(t, s, 0.63),
    "--dot-off": mix(s, t, dark ? 0.07 : 0.15),
    "--red": p.primary,
    "--accent": p.primary,
    "--on-accent": contrast(p.primary),
    "--on-ink": contrast(t),
    "--scrim": dark ? "rgba(0, 0, 0, 0.6)" : "rgba(0, 0, 0, 0.25)",
  };
}

/** CSS with everything it would fetch from the web taken out (offline mode). */
export function offlineCss(css: string): string {
  return css
    .replace(/@import\s+(url\(\s*)?["']?\s*(https?:)?\/\/[^;]*(;|$)/gi, "")
    .replace(/url\(\s*["']?\s*(https?:)?\/\/[^)]*\)/gi, "none");
}

const STACKS: Record<Exclude<FontChoice, "custom" | "file">, string> = {
  inter: `"Inter", system-ui, -apple-system, "Segoe UI", sans-serif`,
  doto: `"Doto", "Inter", system-ui, sans-serif`,
  system: `system-ui, -apple-system, "Segoe UI", Roboto, Ubuntu, Cantarell, sans-serif`,
  serif: `"Iowan Old Style", "Palatino Linotype", Palatino, Georgia, "Noto Serif", serif`,
  mono: `ui-monospace, "JetBrains Mono", "Cascadia Code", "DejaVu Sans Mono", Menlo, monospace`,
};

function fontStack(f: Settings["font"], which: FontChoice): string {
  if (which === "custom") {
    const name = f.custom.replace(/["\\;{}<>]/g, "").trim();
    return name ? `"${name}", ${STACKS.inter}` : STACKS.inter;
  }
  if (which === "file") return f.file ? `"SonoUserFont", ${STACKS.inter}` : STACKS.inter;
  return STACKS[which];
}

import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "./api";
import { mac } from "./platform";
import { narrow } from "./narrow.svelte";

// ---- the store ----

class Skin {
  s = $state<Settings>(load());
  /** Goes up on every change. */
  rev = $state(0);
  /** The light/dark choice from Settings, so the Sono preset can build on it. */
  baseDark = $state(true);

  get vis(): VisSettings {
    return this.s.vis;
  }

  get preset(): Preset {
    return PRESETS.find((p) => p.id === this.s.preset) ?? PRESETS[0];
  }

  /** A mode the theme insists on, or null to follow Settings' System/Light/Dark. */
  get mode(): Mode | null {
    return this.preset.palette?.mode ?? null;
  }

  /** The palette in use: preset (or plain Sono light/dark) plus colours picked by hand. */
  get palette(): Palette {
    const base = this.preset.palette ?? BASE[this.baseDark ? "dark" : "light"];
    return { ...base, ...this.s.colors };
  }

  // ---- what's on screen ----

  /** Whether a button shows (ids in layout.ts). */
  has(id: string): boolean {
    return exists(id) && !this.s.layout.hidden.includes(id);
  }

  /** Take a button away, or put it back. */
  showButton(id: string, on: boolean) {
    this.set((s) => (s.layout.hidden = on ? s.layout.hidden.filter((x) => x !== id) : [...s.layout.hidden.filter((x) => x !== id), id]));
  }

  bar: Bar = $derived.by(() => bar(this.s.layout, net.offlineMode, narrow.on));
  home: TabId = $derived.by(() => home(this.s.layout, this.bar));
  gear: boolean = $derived.by(() => gearShown(this.s.layout, this.bar));

  /** A tab's name: yours, or Sono's. */
  tabName(id: BarId, label: string): string {
    return this.s.layout.names[id]?.trim() || label;
  }

  /** The page and the bars around it are one surface, not a card on a darker background. */
  joined: boolean = $derived.by(() => this.s.layout.edges === "joined" || (this.s.layout.edges === "auto" && narrow.on));

  /** Ready-made versions to pick from (Sono Offline already is one). */
  readonly versions: Version[] = standalone ? [] : [justMyLibrary(phone)];

  /** Whether Sono is set up exactly as this version. */
  isVersion(v: Version): boolean {
    const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
    return net.offlineMode === v.offline && same(this.s.layout, v.layout) && same(this.s.player, v.player);
  }

  /** Whether the quick Go offline / Go online button is there. "Just my library" is offline for
   *  good, so it has neither the button nor the note that comes with it. */
  offlineButton: boolean = $derived.by(() => exists("go-offline") && this.has("go-offline") && !this.versions.some((v) => this.isVersion(v)));

  /** Switch to a whole version of Sono. What you had comes back with `leaveVersion`. */
  useVersion(v: Version) {
    this.set((s) => {
      s.before ??= $state.snapshot({ layout: s.layout, player: s.player, offline: net.offlineMode }) as Settings["before"];
      s.layout = structuredClone(v.layout);
      s.player = { ...v.player };
    });
    return net.setOfflineMode(v.offline);
  }

  leaveVersion() {
    const was = this.s.before ?? { layout: defaultLayout(), player: defaultPlayer(), offline: false };
    this.set((s) => {
      s.layout = readLayout($state.snapshot(was.layout));
      s.player = { ...was.player };
      s.before = null;
    });
    return net.setOfflineMode(was.offline);
  }

  /** Whether a section differs from its default (so its reset button has something to do). */
  changed(section: Section): boolean {
    const d = defaults();
    if (section === "preset") return this.s.preset !== d.preset;
    return JSON.stringify(this.s[section]) !== JSON.stringify(d[section]);
  }

  get anyChanged(): boolean {
    return (["preset", "colors", "background", "font", "window", "widgets", "vis", "lyrics", "css", "layout", "player", "motion"] as Section[]).some((k) => this.changed(k));
  }

  /** Change settings, then save and repaint. */
  set(fn: (s: Settings) => void) {
    fn(this.s);
    this.save();
  }

  pickPreset(id: string) {
    this.set((s) => {
      s.preset = id;
      s.colors = {}; // hand-picked colours belonged to the old preset
    });
  }

  reset(section: Section) {
    const d = defaults();
    this.set((s) => {
      if (section === "preset") s.preset = d.preset;
      else (s as Record<string, unknown>)[section] = d[section];
    });
  }

  resetAll() {
    this.s = defaults();
    this.save();
  }

  /** Save and repaint. False when something big (a background picture, a font file, a CSS
   *  folder) didn't fit in storage: it still applies until Sono closes, and everything
   *  else (colours, visualizer, ...) is still remembered without it. */
  save() {
    this.rev++;
    try {
      localStorage.setItem(KEY, JSON.stringify(this.s));
      return true;
    } catch {
      // used to give up on the whole save, so every later change was quietly lost too
      const slim: Settings = JSON.parse(JSON.stringify(this.s));
      slim.background.image = null;
      slim.font.file = null;
      slim.css.folder = null;
      try {
        localStorage.setItem(KEY, JSON.stringify(slim));
      } catch {
        /* storage is full of something else; nothing more to do */
      }
      return false;
    }
  }

  /** The CSS for the theme builder part (not the hand-written CSS). */
  css(): string {
    const s = this.s;
    const d = defaults();
    const out: string[] = [];
    const custom = Object.keys(s.colors).length > 0 || s.preset !== "sono";
    const see = s.background.image ? s.background.see : 0;
    const opacity = s.window.opacity;

    const root: Record<string, string> = {};
    if (custom || opacity < 1 || see > 0) Object.assign(root, tokens(this.palette, opacity, see));

    const v = s.vis;
    root["--vis-color"] = v.color ?? "var(--ink)";
    root["--vis-peak"] = v.peakColor ?? "var(--red)";
    root["--vis-off"] = "var(--dot-off)";

    if (s.font.body !== d.font.body) root["--font"] = fontStack(s.font, s.font.body);
    if (s.font.display !== d.font.display) root["--dot"] = fontStack(s.font, s.font.display);

    const c = s.layout.corners;
    if (c !== 1) for (const [k, px] of [["--r-s", 12], ["--r-m", 20], ["--r-l", 28]] as const) root[k] = `${Math.round(px * c)}px`;
    if (s.layout.covers !== 1) root["--covers"] = String(s.layout.covers);

    if (s.font.file) {
      out.push(`@font-face { font-family: "SonoUserFont"; src: url("${s.font.file.data}"); font-display: swap; }`);
    }
    // :root[data-theme] beats app.css's own :root[data-theme="dark"] blocks
    out.push(`:root[data-theme] {\n${Object.entries(root).map(([k, val]) => `  ${k}: ${val};`).join("\n")}\n}`);

    if (opacity < 1 || s.background.image) {
      out.push(`html { background: var(--bg) !important; } body { background: transparent !important; }`);
    }
    if (s.background.image) {
      const blur = s.background.blur;
      const bg = parseColor(this.palette.background);
      out.push(
        `body::before { content: ""; position: fixed; inset: ${-blur * 2}px; z-index: -1; pointer-events: none;` +
          ` background: linear-gradient(rgba(${bg.join(", ")}, ${s.background.dim}), rgba(${bg.join(", ")}, ${s.background.dim})), url("${s.background.image}") center / cover no-repeat;` +
          ` filter: ${blur ? `blur(${blur}px)` : "none"}; opacity: ${opacity}; }`,
      );
    }
    return out.join("\n");
  }

  /** The hand-written / imported CSS, applied after everything else. */
  userCss(): string {
    if (!this.s.css.on) return "";
    const css = [this.s.css.folder?.css ?? "", this.s.css.custom].filter(Boolean).join("\n\n");
    return net.offlineMode ? offlineCss(css) : css;
  }

  /** Current colours as a :root block, a starting point for the CSS editor. */
  starterCss(): string {
    const t = tokens(this.palette, 1, 0);
    const keys = ["--bg", "--surface", "--surface-2", "--surface-3", "--line", "--ink", "--ink-2", "--ink-3", "--dot-off", "--red", "--on-ink"];
    return (
      `/* Sono theme. Change any value, it applies as you type. */\n:root[data-theme] {\n` +
      keys.map((k) => `  ${k}: ${t[k]};`).join("\n") +
      `\n  --vis-color: var(--ink);\n  --vis-peak: var(--red);\n  --font: "Inter", system-ui, sans-serif;\n  --r-s: 12px;\n  --r-m: 20px;\n  --r-l: 28px;\n}\n`
    );
  }
}

export const skin = new Skin();

/**
 * Keeps two <style> tags on the page in step with the settings. Call once from App;
 * returns a cleanup function.
 */
export function mountSkin(): () => void {
  const builder = document.createElement("style");
  builder.id = "sono-skin";
  const user = document.createElement("style");
  user.id = "sono-user-css";
  document.head.append(builder, user);
  const stop = $effect.root(() => {
    $effect(() => {
      void skin.rev;
      void skin.baseDark;
      builder.textContent = skin.css();
      user.textContent = skin.userCss();
      // canvases cache colours by this; see theme.ts
      document.documentElement.dataset.skin = `${skin.rev}.${skin.baseDark ? 1 : 0}`;
    });
    // Mac: frost the desktop behind the window while it's see-through
    let blurred = false;
    $effect(() => {
      const on = mac && skin.s.window.opacity < 1 && skin.s.window.blur;
      if (on === blurred) return;
      blurred = on;
      api.windowBlur(on).catch(() => {});
    });
    // what CSS needs to know: whether the page is one surface, and how lively things move
    $effect(() => {
      document.documentElement.classList.toggle("joined", skin.joined);
      document.documentElement.dataset.motion = skin.s.motion.style;
    });
    let zoom = 1;
    $effect(() => {
      const z = skin.s.font.zoom;
      if (z === zoom) return;
      zoom = z;
      getCurrentWebview().setZoom(z).catch(() => {});
    });
  });
  return () => {
    stop();
    builder.remove();
    user.remove();
  };
}

export { readAsDataUrl, pictureToDataUrl, cssFromFolder } from "./skinfiles";

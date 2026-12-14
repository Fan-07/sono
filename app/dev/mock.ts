// Run the interface in a plain browser with a pretend backend, for working on the UI
// without building Rust:  npm run dev, then open http://localhost:1420/dev/mock.html
// Query options: ?screen=listen|library|cipher|settings &mode=reveal|hide &theme=light|dark
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { CarrierInfo, CipherInfo, Found, LibraryView, Status } from "../src/lib/api";

const q = new URLSearchParams(location.search);
if (q.get("theme")) localStorage.setItem("sono.theme", q.get("theme")!);
localStorage.setItem("sono.volume", "0.7");

const albums = [
  { id: "a1", title: "Glass Rooms", artist: "Mira Vale", year: 2026 },
  { id: "a2", title: "Night Signals", artist: "Ostrava", year: 2025 },
  { id: "a3", title: "Salt Year", artist: "The Quiet Hours", year: 2024 },
  { id: "a4", title: "Field Notes", artist: "Juno Park", year: 2023 },
];
const names = ["Paper Moons", "Static Bloom", "Low Tide Hours", "Relay", "Northern Lines", "Afterglow", "Harbour", "Weightless", "Sodium", "Kites", "Overpass", "Morning Light"];
const tracks = names.map((title, i) => {
  const a = albums[i % 4];
  return { id: `t${i}`, path: `/music/${a.title}/${title}.flac`, title, artist: a.artist, album: a.title, album_id: a.id, track_no: Math.floor(i / 4) + 1, disc: null, year: a.year, duration: 160 + i * 17 };
});
const library: LibraryView = {
  folders: ["/home/you/Music"],
  albums: albums.map((a) => ({ ...a, tracks: tracks.filter((t) => t.album_id === a.id).map((t) => t.id), duration: 600 })),
  tracks,
};
const playing = q.get("screen") === "listen";
const status: Status = {
  track: playing ? { ...tracks[0] } : null,
  position: 71, duration: tracks[0].duration, playing, volume: 0.7, shuffle: false, repeat: "off",
  index: 0, count: 4, loading: false, up_next: tracks.slice(1, 4),
};
const found: Found[] = [1, 8.5, 16, 23.5].map((s) => ({ start: s, end: s + 3.2, low_hz: 15000, high_hz: 18900, encrypted: true, bytes: 71, confidence: 0.93 }));
const cipher: CipherInfo = { path: "/music/song.sono.wav", name: "song.sono.wav", duration: 30, sample_rate: 48000, max_hz: 24000, found };
const carrier: CarrierInfo = { path: "/music/Paper Moons.flac", name: "Paper Moons.flac", duration: 30, sample_rate: 48000, capacity: [2010, 2010, 2010], lock_overhead: 56, suggested_out: "/music/Paper Moons.sono.wav" };

function graph(t0: number, t1: number, w: number, h: number, log: boolean) {
  const lv = new Uint8Array(w * h);
  let seed = 7;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  for (let y = 0; y < h; y++) {
    const f = 1 - (y + 0.5) / h;
    const hz = log ? 20 * (24000 / 20) ** f : f * 24000;
    for (let x = 0; x < w; x++) {
      const t = t0 + ((x + 0.5) / w) * (t1 - t0);
      let v = 70 + rnd() * 40 - hz / 400;
      if (Math.abs(hz - 220) < 40 || Math.abs(hz - 440) < 30 || Math.abs(hz - 1760) < 25) v = 200 + rnd() * 20;
      if (hz < 300) v += 60;
      if (hz > 15000 && hz < 18900) {
        const box = found.find((b) => t >= b.start && t <= b.end);
        v = box ? (((Math.floor(t * 21.5) * 31 + Math.floor((hz - 15000) / 129)) * 2654435761) >>> 28) & 1 ? 180 : 40 : 4;
      }
      lv[y * w + x] = Math.max(0, Math.min(255, v));
    }
  }
  let s = "";
  for (let i = 0; i < lv.length; i += 8192) s += String.fromCharCode(...lv.subarray(i, i + 8192));
  return { width: w, height: h, t0, t1, levels: btoa(s) };
}

mockWindows("main");
mockIPC(
  (cmd, args) => {
    const a = (args ?? {}) as Record<string, any>;
    switch (cmd) {
      case "status": return status;
      case "library_get": return library;
      case "cover": return null;
      case "set_volume": case "seek": return null;
      case "toggle": status.playing = !status.playing; return status;
      case "cipher_open": return cipher;
      case "cipher_graph": return graph(a.t0, a.t1, a.width, a.height, a.log);
      case "carrier_open": return carrier;
      case "cli_status": return { path: "/usr/bin/sono", version: "1.0.0" };
      case "plugin:window|theme": return q.get("theme") ?? "dark";
      default: return null;
    }
  },
  { shouldMockEvents: true },
);

await import("../src/main");
const { app } = await import("../src/lib/store.svelte");
const screen = q.get("screen");
if (screen) app.screen = screen as typeof app.screen;
if (screen === "cipher") {
  const mode = (q.get("mode") ?? "reveal") as "reveal" | "hide";
  app.cipherRequest = { path: mode === "hide" ? carrier.path : cipher.path, mode, id: 1 };
}
if (playing) {
  let t = 0;
  setInterval(() => {
    t += 1 / 30;
    const bands = Array.from({ length: 48 }, (_, i) => Math.max(0, 230 - i * 4 + Math.sin(t * 3 + i * 0.6) * 40 - (i % 7) * 9));
    emit("sono://frame", { bands, peaks: bands.map((b) => Math.min(255, b + 20)), position: 71 + t, playing: true });
  }, 33);
}

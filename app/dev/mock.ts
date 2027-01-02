// Run the interface in a plain browser with a pretend backend, for working on the UI
// without building Rust:  npm run dev, then open http://localhost:1420/dev/mock.html
// Query options: &q=kalua (a search on Discover) &history=0 &offline=1 &slow=1 ?screen=listen|library|discover|cipher|settings &tab=playlists (what Library shows) &open=p1 (a playlist) &mode=reveal|hide &theme=light|dark &empty=1 (Cipher with nothing open) &long=1 (a very long song name) &welcome=1 (the first-time screen) &name=Fawn&face=cat (a profile)
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { CarrierInfo, CipherInfo, Found, LibraryView, Status } from "../src/lib/api";

const q = new URLSearchParams(location.search);
if (q.get("theme")) localStorage.setItem("sono.theme", q.get("theme")!);
localStorage.setItem("sono.volume", "0.7");
if (q.get("name")) localStorage.setItem("sono.profile", JSON.stringify({ name: q.get("name"), picture: q.get("face") ? `face:${q.get("face")}` : null }));
if (q.get("welcome")) localStorage.setItem("sono.welcome", '{"state":"due"}');

const albums = [
  { id: "a1", title: "Glass Rooms", artist: "Mira Vale", year: 2026 },
  { id: "a2", title: "Night Signals", artist: "Ostrava", year: 2025 },
  { id: "a3", title: "Salt Year", artist: "The Quiet Hours", year: 2024 },
  { id: "a4", title: "Field Notes", artist: "Juno Park", year: 2023 },
];
const names = ["Paper Moons", "Static Bloom", "Low Tide Hours", "Relay", "Northern Lines", "Afterglow", "Harbour", "Weightless", "Sodium", "Kites", "Overpass", "Morning Light"];
const tracks = names.map((title, i) => {
  const a = albums[i % 4];
  return { id: `t${i}`, path: `${/Android/.test(navigator.userAgent) ? "/storage/emulated/0/Music" : "/music"}/${a.title}/${title}.flac`, title, artist: a.artist, album: a.title, album_id: a.id, album_artist: "", track_no: Math.floor(i / 4) + 1, disc: null, year: a.year, duration: 160 + i * 17 };
});
// &many=300: that many more albums, to see how a big library holds up
for (let i = 0; i < Number(q.get("many") ?? 0); i++) {
  const a = { id: `m${i}`, title: `Album number ${i}`, artist: ["Mira Vale", "Ostrava", "Juno Park"][i % 3], year: 2000 + (i % 25) };
  albums.push(a);
  for (let k = 0; k < 8; k++) tracks.push({ ...tracks[0], id: `m${i}-${k}`, path: `/music/${i}/${k}.flac`, title: `Song ${k + 1}`, artist: k === 5 ? `${a.artist}, Salt Year` : a.artist, album: a.title, album_id: a.id, track_no: k + 1, year: a.year });
}
const library: LibraryView = {
  folders: ["/home/you/Music"],
  albums: albums.map((a) => ({ ...a, tracks: tracks.filter((t) => t.album_id === a.id).map((t) => t.id), duration: 600 })),
  tracks,
  merges: [],
};
// the way the real one does it: albums are worked out again from the names
const lead = (s: string) => s.split(/, | feat/)[0].toLowerCase();
const idFor = (t: (typeof tracks)[number]) => albums.find((a) => a.title.toLowerCase() === t.album.toLowerCase() && lead(a.artist) === lead(t.album_artist || t.artist))?.id ?? "e" + [...`${t.album}|${lead(t.album_artist || t.artist)}`.toLowerCase()].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
function regroup(done: number, merged?: string) {
  const by = new Map<string, LibraryView["albums"][number]>();
  for (const t of library.tracks) {
    t.album_id = idFor(t as (typeof tracks)[number]);
    const al = by.get(t.album_id) ?? { id: t.album_id, title: t.album, artist: t.album_artist || t.artist, year: t.year, tracks: [], duration: 0 };
    al.tracks.push(t.id);
    al.duration += t.duration;
    by.set(t.album_id, al);
  }
  library.albums = [...by.values()];
  const failed = q.get("fail") ? [["Relay", "the file is read-only"]] : [];
  return { library: structuredClone(library), done: done - failed.length, failed, merged };
}
const undo = new Map<string, typeof tracks>();
let hidden = q.get("nosongs") === "1";
const playing = q.get("screen") === "listen" || q.get("play") === "1"; // ?play=1: something playing on any screen
// ?sleep=30 starts with the sleep timer set
let sleep = { ends_at: q.get("sleep") ? Date.now() + Number(q.get("sleep")) * 60_000 : null, end_of_song: false };
const status: Status = {
  // &long=1: a song with a very long name and artist, to check nothing gets cut off
  track: playing ? (q.get("long") ? { ...tracks[0], title: "Everything I Never Said Under the Northern Lights (Extended Night Drive Version)", artist: "Mira Vale, The Quiet Hours & Juno Park" } : { ...tracks[0] }) : null,
  position: 71, duration: tracks[0].duration, exact: true, playing: playing && !q.get("paused"), volume: 0.7, speed: 1, shuffle: false, repeat: "off",
  index: 0, count: 4, loading: false, up_next: tracks.slice(1, 4), similar_from: 1,
  hidden: q.get("secret") ? { copies: 2, locked: q.get("secret") === "locked" } : null,
};
// &web=1: the song playing is an online one (&web=keep: its artist only allows streaming)
const webSong = { id: "audius:9", source: "audius", title: tracks[0].title, artist: tracks[0].artist, album: "", duration: tracks[0].duration, art: null, stream: "https://x/9", downloadable: q.get("web") !== "keep", license: null, page: null, genre: null } as const;
const haveIt = new Set<string>();
if (q.get("web") && status.track) status.track = { ...status.track, id: webSong.id, url: webSong.stream, song: { ...webSong } };
let beat: ReturnType<typeof setInterval> | undefined;
const locked = q.get("locked") === "1";
const offline = q.get("offline") === "1";
// ?mode=... is Cipher's; ?offmode=1 starts in offline mode, ?skin={json} with theme settings
if (q.get("offmode") !== null) localStorage.setItem("sono.offlineMode", q.get("offmode") === "1" ? "on" : "off");
if (q.get("skin")) localStorage.setItem("sono.skin", q.get("skin")!);
let offlineMode = localStorage.getItem("sono.offlineMode") === "on";
const found: Found[] = [1, 8.5, 16, 23.5].map((s) => ({ start: s, end: s + 3.2, low_hz: 15000, high_hz: 18900, encrypted: locked, bytes: locked ? 71 : 35, confidence: 0.93 }));

// simple generated album art, so the library has something to show
function art(id: string): string {
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const palettes = [["#f1ece4", "#e4572e", "#f3a712", "#a8201a"], ["#0f1923", "#2e86ab", "#57c4e5", "#f6ae2d"], ["#1b1b1b", "#d1d1d1", "#ff3b30", "#7a7a7a"], ["#e9e4f0", "#5b4b8a", "#a49ad6", "#ef6f6c"]];
  const p = palettes[h % palettes.length];
  let circles = "";
  for (let i = 0; i < 9; i++) {
    h = (h * 1103515245 + 12345) >>> 0;
    circles += `<circle cx="${h % 300}" cy="${(h >> 8) % 300}" r="${30 + ((h >> 16) % 110)}" fill="${p[1 + (i % 3)]}" opacity="0.9"/>`;
  }
  return "data:image/svg+xml;base64," + btoa(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300"><rect width="300" height="300" fill="${p[0]}"/>${circles}</svg>`);
}
const cipher: CipherInfo = { path: "/music/song.sono.wav", name: "song.sono.wav", duration: 30, sample_rate: 48000, max_hz: 24000, found };
const carrier: CarrierInfo = { path: "/music/Paper Moons.flac", name: "Paper Moons.flac", duration: 30, sample_rate: 48000, capacity: [2010, 2010, 2010], lock_overhead: 56, suggested_out: "/music/Paper Moons.sono.wav" };

function graph(t0: number, t1: number, w: number, h: number, log: boolean) {
  const lv = new Uint8Array(w * h);
  let seed = 7;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  const bit = (a: number, b: number) => ((Math.imul(a * 7919 + b * 104729 + 17, 2654435761) >>> 13) & 1) === 1;
  const notes = [220, 247, 196, 262, 220, 175, 196, 247];
  for (let x = 0; x < w; x++) {
    const t = t0 + ((x + 0.5) / w) * (t1 - t0);
    const root = notes[Math.floor(t / 1.875) % notes.length];
    const beat = (t * 2) % 1;
    const kick = Math.exp(-beat * 9);
    const hat = Math.exp(-((t * 4) % 1) * 30);
    const box = found.find((b) => t >= b.start && t <= b.end);
    for (let y = 0; y < h; y++) {
      const f = 1 - (y + 0.5) / h;
      const hz = log ? 20 * (24000 / 20) ** f : f * 24000;
      let v = 95 - hz / 260 + rnd() * 30;
      for (let k = 1; k <= 12; k++) {
        const d = Math.abs(hz - root * k) / (6 + k * 1.5);
        if (d < 3) v = Math.max(v, 235 - k * 9 - d * 20 + rnd() * 10);
      }
      if (hz < 140) v = Math.max(v, 150 + kick * 90);
      if (hz > 6000 && hz < 14500) v = Math.max(v, 70 + hat * 110 * (1 - hz / 16000) + rnd() * 25);
      if (hz >= 15000 && hz <= 18900) {
        if (box) {
          const sym = Math.floor((t - box.start) / 0.0464);
          const carrier = Math.floor((hz - 15000) / 64.6);
          const pair = carrier >> 1;
          const on = (carrier & 1) === (bit(sym, pair) ? 1 : 0);
          v = on ? 185 + rnd() * 20 : 25 + rnd() * 20;
        } else v = 6 + rnd() * 10;
      }
      lv[y * w + x] = Math.max(0, Math.min(255, v));
    }
  }
  let s = "";
  for (let i = 0; i < lv.length; i += 8192) s += String.fromCharCode(...lv.subarray(i, i + 8192));
  return { width: w, height: h, t0, t1, levels: btoa(s) };
}

// the public library and playlists
const webNames: [string, string, string, boolean][] = [
  ["Rainy Window", "Kalua", "audius", true], ["Slow Bloom", "Ostrava", "archive", true], ["Coffee at Dawn", "Mira Vale", "audius", false],
  ["Late Bus Home", "Juno Park", "jamendo", true], ["Paper Planes", "The Quiet Hours", "audius", true], ["Neon Drizzle", "Kalua", "archive", true],
  ["Soft Static", "Lumen", "openverse", false], ["Window Seat", "Ostrava", "ccmixter", true],
];
const webTracks = webNames.map(([title, artist, source, downloadable], i) => ({
  id: `${source}:w${i}`, source, title, artist, album: "", duration: 140 + i * 23, art: "x", stream: "", downloadable,
  license: source === "archive" ? "https://creativecommons.org/licenses/by/4.0/" : null, page: "https://example.org", genre: "Lo-Fi",
}));
let mockOffline: any[] = [];
let playlists: any[] = q.get("playlists") === "0" ? [] : [
  { id: "p1", name: "Rainy day", icon: "🌧️", picture: null, description: "Soft songs for grey afternoons", source: null, created: 1,
    items: [
      ...webTracks.slice(0, 4).map((w) => ({ title: w.title, artist: w.artist, album: "", duration: w.duration, local: null, web: { ...w, stream: w.stream || "https://x/song", preview: false } })),
      { title: tracks[2].title, artist: tracks[2].artist, album: tracks[2].album, duration: tracks[2].duration, local: tracks[2].path, web: null },
      { title: "Blinding Lights", artist: "The Weeknd", album: "", duration: 200, local: null, web: null },
      // ?ask=1: songs that weren't found, while a longer one was
      ...(q.get("ask") ? [webTracks[4], webTracks[7]].map((w) => ({ title: w.title, artist: w.artist, album: "", duration: w.duration - 22, local: null, web: null, maybe: { ...w, stream: "https://x/song", preview: false } })) : []),
    ], repeats: q.get("ask") ? 1 : 0 },
  { id: "p2", name: "Focus", icon: "📚", picture: null, description: "", source: null, created: 2, items: [] },
  { id: "p3", name: "Road trip", icon: "🚗", picture: art("road"), description: "", source: "https://open.spotify.com/playlist/x", created: 3, items: [] },
];

let mockHistory: any[] = q.get("history") === "0" ? [] : [
  { kind: "artist", text: "Kalua", artist: { name: "Kalua", art: "x", songs: 2, plays: 0, followers: 12400, id: "audius:1" } },
  { kind: "query", text: "rainy lofi" },
  { kind: "song", text: "Window Seat", track: webTracks[7] },
  { kind: "query", text: "ostrava live" },
];
let mockRecent: any[] = [...webTracks.slice(0, 5).map((w, i) => ({ item: { id: w.id, path: "/c", title: w.title, artist: w.artist, album: ["Night Tram", "Salt Year", "Field Notes", "Low Tide Hours", "Slow Bloom"][i], album_id: `web:${w.id}`, duration: w.duration, url: "x", art: "x" }, plays: 2, last: 1 })),
  ...tracks.slice(0, 3).map((t) => ({ item: { ...t }, plays: 1, last: 1 }))];

mockWindows("main");
mockIPC(
  (cmd, args) => {
    const a = (args ?? {}) as Record<string, any>;
    switch (cmd) {
      case "status": return status;
      case "library_get": return hidden ? { folders: [], albums: [], tracks: [] } : library;
      case "first_run": return { hadData: false, installed: null, updated: false };
      case "library_import": return library;
      case "library_rescan": if (!q.get("fail")) return library; throw { code: "error", message: 'task 119 panicked with message "end byte index 18 is not a char boundary"' }; // to see how errors look
      // &nosongs=1: a phone that hasn't shown its music yet
      case "phone_music": if (!a.ask) return null; hidden = false; return library;
      case "phone_wave": return a.on ?? true;
      case "phone_add_widget": return true;
      case "phone_take_opened": case "phone_bars": case "phone_immersive": return null;
      case "desktop_take_opened": return [];
      case "storage_info": case "storage_clear_cache": return { songs: 412_000_000, song_count: 12, cache: cmd === "storage_info" ? 187_000_000 : 0 };
      case "plugin:dialog|message": return Object.values(a.buttons ?? {}).flat()[0] ?? "Ok"; // yes to everything
      case "own_music_dir": return library.tracks[1]?.path.replace(/\/[^/]+$/, "") ?? "/music/Sono"; // one album's songs are Sono's own
      case "web_copies": return a.tracks.map((t: { id: string }) => (haveIt.has(t.id) ? [`/music/Sono/${t.id}.mp3`] : []));
      case "songs_delete": {
        const gone = library.tracks.filter((t) => a.paths.includes(t.path)).map((t) => t.id);
        library.tracks = library.tracks.filter((t) => !gone.includes(t.id));
        library.albums = library.albums.map((x) => ({ ...x, tracks: x.tracks.filter((t) => !gone.includes(t)) })).filter((x) => x.tracks.length);
        for (const p of a.paths) haveIt.delete(String(p).split("/").pop()!.replace(".mp3", ""));
        playlists = playlists.map((p) => ({ ...p, items: p.items.map((i: any) => (a.paths.includes(i.local) ? { ...i, local: null } : i)) }));
        return { library: structuredClone(library), playlists, kept: [], failed: q.get("fail") ? ["Permission denied (os error 13)"] : [] };
      }
      case "cover": if (q.get("nocovers") || a.albumId === "web:artist:nameless") return null; return String(a.albumId).startsWith("web:") ? art(a.albumId) : art(a.albumId);
      case "cipher_reveal": return { kind: "text", text: "meet me where the river bends. bring the blue umbrella.", found: found[0] };
      case "set_similar": status.similar_from = a.on ? 1 : null; return status;
      case "play_different": return new Promise((ok) => setTimeout(() => ok(Object.assign(status, { track: { ...library.tracks[6] } })), Number(q.get("find") ?? 900)));
      case "set_volume": case "set_blend": case "seek": case "set_visuals": return null;
      // &beat=0.8: a beat twice a second, that hard
      case "set_beats": clearInterval(beat); if (a.on) beat = setInterval(() => emit("sono://beat", Number(q.get("beat") ?? 0.6)), 500); return null;
      // &plain=1: words without times. &cut=20: the copy playing is that much longer than its name says
      case "lyrics_translate": return { from: "en", lines: (a.lines as string[]).map((l) => l && (q.get("say") ?? `(${a.to}) ${[...l].reverse().join("")}`)) };
      case "lyrics_get": if (q.get("nolyrics")) return null; if (q.get("plain")) return { plain: Array.from({ length: 40 }, (_, i) => (i % 6 === 5 ? "" : `Line ${i + 1} of a song with no times to it`)).join("\n"), synced: [], instrumental: false, source: "LRCLIB" }; return {
        plain: "", instrumental: false, source: "LRCLIB",
        synced: ["Morning light on the water", "I was waiting by the door", "Every song we never finished", "Plays a little louder now", "", "So hold the note a little longer", "Let the river take the rest", "Every song we never finished", "Is the one I love the best"]
          .map((text, i) => ({ at: 58 + i * 4, text })),
      };
      case "set_speed": status.speed = a.speed; return status;
      case "sleep_get": return sleep;
      case "sleep_set":
        sleep = a.endOfSong ? { ends_at: null, end_of_song: true } : a.minutes ? { ends_at: Date.now() + a.minutes * 60_000, end_of_song: false } : { ends_at: null, end_of_song: false };
        return sleep;
      case "next": case "prev": {
        if (!status.up_next.length) return status;
        const i = library.tracks.findIndex((t: any) => t.id === status.track?.id);
        status.track = { ...library.tracks[(i + (cmd === "next" ? 1 : library.tracks.length - 1)) % library.tracks.length] };
        return status;
      }
      case "toggle": status.playing = !status.playing; return status;
      case "queue_add": {
        const add = (a.ids as string[]).map((id) => library.tracks.find((t: any) => t.id === id)).filter(Boolean);
        status.up_next = a.next ? [...add, ...status.up_next] : [...status.up_next, ...add];
        status.count = status.up_next.length + 1;
        return status;
      }
      case "queue_remove": status.up_next = status.up_next.filter((_: any, i: number) => i !== a.index - status.index - 1); return status;
      case "queue_remove_many": { const gone = a.songs.map((x: any) => x[0] - status.index - 1); status.up_next = status.up_next.filter((_: any, i: number) => !gone.includes(i)); return { ...status }; }
      case "queue_play_next": { const up = a.songs.map((x: any) => x[0] - status.index - 1); status.up_next = [...up.map((i: number) => status.up_next[i]), ...status.up_next.filter((_: any, i: number) => !up.includes(i))]; return { ...status }; }
      case "playlist_queue": case "web_queue": return { ...status };
      case "queue_clear": status.up_next = []; return status;
      case "cipher_open": return a.path ? { ...cipher, path: a.path, name: String(a.path).split("/").pop() } : cipher;
      case "cipher_graph": return graph(a.t0, a.t1, a.width, a.height, a.log);
      case "carrier_open": return a.path ? { ...carrier, path: a.path, name: String(a.path).split("/").pop() } : carrier;
      case "cli_status": return { path: "/usr/bin/sono", version: "1.2.0" };
      case "update_check": return { current: "1.2.0", latest: "1.3.0", newer: true, page: "https://github.com/Fan-07/sono/releases/tag/v1.3.0", command: q.get("os") === "windows" ? null : "sono update" };
      case "update_install": return null;
      case "open_github": case "restart_app": return null;
      // ?offline=1: no internet. The online bits fail the way the real backend does.
      case "net_check": case "net_online": return !offline && !offlineMode;
      case "offline_mode_get": return offlineMode;
      // &gone=1: the playing song isn't downloaded, so going offline stops it
      case "offline_mode_set":
        offlineMode = a.on;
        if (a.on) {
          const was = status.track;
          status.playing = false;
          if (q.get("gone") && was) {
            Object.assign(status, { track: null, up_next: [], count: 0 });
            emit("sono://toast", `You're offline, and “${was.title}” isn't in your downloads, so it stopped.`);
          }
          emit("sono://status", { ...status });
        }
        return a.on;
      case "library_edit_tags":
        for (const t of library.tracks.filter((t) => a.ids.includes(t.id)))
          for (const k of ["title", "artist", "album", "album_artist", "year"] as const) if (a.edit[k] != null) (t as any)[k] = a.edit[k];
        return regroup(a.ids.length);
      case "library_rename_artist":
        for (const t of library.tracks.filter((t) => a.ids.includes(t.id))) t.artist = t.artist.replace(a.from, a.to);
        return regroup(a.ids.length);
      case "library_merge_albums": {
        const to = library.albums.find((x) => x.id === a.into)!;
        const from = library.tracks.filter((t) => a.from.includes(t.album_id));
        const id = String(Date.now());
        undo.set(id, structuredClone(from) as typeof tracks);
        library.merges!.push({ id, tracks: from.map((t) => t.id) });
        for (const t of from) Object.assign(t, { album: to.title, album_artist: to.artist, year: to.year });
        return regroup(from.length, id);
      }
      case "library_unmerge": {
        const was = undo.get(a.id)!;
        for (const w of was) Object.assign(library.tracks.find((t) => t.id === w.id)!, w);
        library.merges = library.merges!.filter((m) => m.id !== a.id);
        return regroup(was.length);
      }
      case "web_offline_ready": return (a.tracks as { id: string }[]).filter((_, i) => i % 2 === 0).map((t) => t.id);
      case "web_search": {
        if (offline) throw { code: "offline", message: "You're offline. Your own songs and anything you've saved still play; online songs come back when the internet does." };
        const want = String(a.query).toLowerCase();
        const top = webTracks.filter((t) => t.artist.toLowerCase() === want);
        return { tracks: [...top, ...webTracks.filter((t) => !top.includes(t))], failed: [] };
      }
      case "web_suggest":
        if (offline) throw { code: "offline", message: "You're offline. Your own songs and anything you've saved still play; online songs come back when the internet does." };
        return { tracks: webTracks, failed: [] };
      case "web_search_live": {
        // a pretend live search: your songs at once, then two libraries a moment apart
        const want = String(a.query).toLowerCase().trim();
        const hit = (x: string) => want.split(/\s+/).every((w) => x.toLowerCase().includes(w));
        const songs = webTracks.filter((t) => hit(`${t.title} ${t.artist}`));
        const artists = [...new Set(songs.map((t) => t.artist))].filter((n) => n.toLowerCase().startsWith(want))
          .map((name) => ({ name, art: "x", songs: songs.filter((t) => t.artist === name).length, plays: 0, followers: 12400, id: "audius:1" }));
        const local = library.tracks.filter((t) => hit(`${t.title} ${t.artist}`)).map((t) => t.id);
        const top = artists[0] ? { kind: "artist", ...artists[0] } : songs[0] ? { kind: "song", ...songs[0] } : local[0] ? { kind: "local", id: local[0] } : null;
        const albums = songs.length > 1 ? [{ title: "Rooftop Sessions", artist: songs[0].artist, art: "x", tracks: songs.slice(0, 3) }] : [];
        const dead = new Set<string>();
        const send = (n: number, done: boolean, delay: number, checked = false) => setTimeout(() => emit("sono://search", {
          seq: a.seq, query: a.query, done, offline: q.get("offline") === "1", provisional: false, pending: done ? [] : ["Internet Archive"], failed: [],
          checked, results: { top: top?.kind === "song" ? { ...top, missing: dead.has(top.id) } : top, tracks: songs.slice(0, n).map((t) => ({ ...t, missing: dead.has(t.id) })), artists, albums: done ? albums : [], local },
        }), delay);
        send(Math.ceil(songs.length / 2), false, 120);
        send(songs.length, true, q.get("slow") ? 60_000 : 500);
        // ?gone=1: some turn out to be unplayable, one after another
        if (q.get("gone")) {
          const odd = songs.filter((_, i) => i % 2 === 0);
          odd.forEach((t, i) => setTimeout(() => dead.add(t.id), 900 + i * 300));
          odd.forEach((_, i) => send(songs.length, true, 950 + i * 300));
        }
        send(songs.length, true, q.get("gone") ? 3200 : 600, true);
        return null;
      }
      case "web_top_artists": return ["Arijit Singh", "Creed", "Kanye West", "Taylor Swift", "Tyler, The Creator", "Billie Eilish", "Nameless"].map((name) => ({ name, art: null, songs: 0, plays: 0, followers: null, id: null, verified: true }));
      case "web_home": case "web_featuring": {
        const who = (name: string) => ({ name, art: "x", songs: 0, plays: 0, followers: 90000, id: "deezer:" + name.length });
        const st = [["Paper Moons", "Mira Vale", "Ostrava", "Juno Park", "Lumen"], [null, "The Quiet Hours", "Kalua", "Mira Vale", "Ostrava"], ["Everything I Never Said Under the Lights", "Juno Park", "Lumen", "Kalua", "Ostrava"], [null, "Ostrava", "Juno Park", "Lumen", "Kalua"], ["Rainy Window", "Kalua", "Mira Vale", "Lumen", "Juno Park"], [null, "Lumen", "Ostrava", "Kalua", "Mira Vale"]]
          .map(([song, a, ...w]) => ({ song, artist: who(a!), with: w.map((x) => who(x!)) }));
        const mixes = ["Soft mornings", "90s rock", "Indie road trip", "Rain on the roof", "Acoustic essentials", "Night shift"].map((title, i) => ({ id: "deezer:" + i, title, art: "x" }));
        if (cmd === "web_featuring") return { stations: [{ ...st[0], song: null, artist: who(a.name) }], releases: [], mixes };
        // &firsthome=1: nothing kept yet, so it has to be fetched
        if (!a.fresh && q.get("firsthome")) return { stations: [], releases: [], mixes: [], old: true };
        const blends = [["Mira Vale", "Ostrava", "Juno Park"], ["The Quiet Hours", "Lumen", "Kalua"], ["Kalua", "Mira Vale", "Lumen"], ["Ostrava", "The Quiet Hours"], ["Juno Park", "Kalua", "Ostrava"]].map((w, i) => ({ number: i + 1, artists: w.map(who) }));
        const home = { blends, stations: st, mixes, old: false, releases: [["Glass Weather", "Mira Vale", "2026-12-18", "album"], ["Undertow", "Ostrava", "2026-12-04", "single"], ["Small Hours", "Kalua", "2026-11-20", "ep"], ["Letters Home", "Juno Park", "2026-10-30", "album"], ["Second Snow", "The Quiet Hours", "2026-10-09", "single"]].map(([title, artist, date, kind], i) => ({ title, artist, date, kind, art: "x", tracks: [], year: 2026, id: "deezer:r" + i })) };
        return a.fresh ? new Promise((ok) => setTimeout(() => ok(home), 1500)) : home;
      }
      case "web_station": case "web_mix": case "web_blend": return new Promise((ok) => setTimeout(() => ok(webTracks), 400));
      case "web_artist": return webTracks.map((t) => ({ ...t, artist: a.name }));
      case "web_artist_albums": return ["Rooftop Sessions", "Night Tram", "Salt Year", "Slow Bloom", "Field Notes", "Paper Moons", "Low Tide Hours"].map((title, i) => ({ title, artist: a.name, art: "x", tracks: [], year: 2026 - i, kind: ["album", "album", "album", "ep", "single", "single", "single"][i], id: "deezer:" + i }));
      case "web_artist_songs": return new Promise((r) => setTimeout(() => r([...a.have, ...a.have.map((t: any) => ({ ...t, id: t.id + "b", title: t.title + " II" }))]), 900));
      case "web_album": if (q.get("noalbum")) throw "offline"; return new Promise((r) => setTimeout(() => r({ tracks: [...webTracks.filter((t) => !a.tracks.some((x: any) => x.id === t.id)).slice(0, 2), ...a.tracks], from: [["Deezer", "https://www.deezer.com"], ["MusicBrainz", null], ["Discogs", "https://www.discogs.com"]] }), a.quick ? 0 : 1200));
      case "web_albums": return [{ title: "Rooftop Sessions", artist: "Kalua", art: "x", tracks: [], count: 5, year: 2021, id: "deezer:1" }, { title: "Night Tram", artist: "Ostrava", art: "x", tracks: [], count: 12, year: 2019, id: "deezer:2" }];
      case "web_genres_ready": return null;
      case "web_complete": { const s = String(a.input).toLowerCase().trim(); return new Promise((r) => setTimeout(() => r([s, s + " live", s + " acoustic", s + " slowed", s + " lyrics", s + " remix"]), 80)); }
      case "web_lasting": {
        const st = ["Lofi Kathmandu", "Radio Swiss Jazz", "SomaFM Groove Salad", "BBC World Service", "Nightwave Plaza"].map((title, i) => ({ ...webTracks[0], id: "radio:" + i, source: "radio", title, artist: ["lofi · chill · Nepal", "jazz · Switzerland", "ambient · United States", "news · United Kingdom", "vaporwave"][i], album: "Live radio", duration: 0, stream: "radio:http://x", downloadable: false }));
        const mx = /mix|sleep|hour|lofi/.test(a.query) || a.always ? ["Slow tape for sleeping", "Rooftop lofi set"].map((title, i) => ({ ...webTracks[i], id: "audius:m" + i, source: "audius", title, duration: 3600 + i * 1900, stream: "https://x/m" })) : [];
        return { mixes: a.query ? mx : [], stations: st };
      }
      case "youtube_page": return null;
      case "pause": status.playing = false; return status;
      case "web_extras": return { playlists: ["Rainy window", "Late trams", "Slow mornings with coffee and rain"].map((title, i) => ({ id: "PL" + i, title, by: ["Mira", "Ostrava", "Kalua"][i], art: "x" })), mixes: /mix|sleep|hour|lofi/.test(a.query) ? [{ ...webTracks[0], id: "youtube:jfKfPfyJRdk", source: "youtube", title: "3 hours of chill lofi for deep sleep", artist: "Rooftop Radio", duration: 10955, stream: "", downloadable: false, page: "https://www.youtube.com/watch?v=jfKfPfyJRdk" }] : [] };
      case "web_playlist": return webTracks.map((t) => ({ title: t.title, artist: t.artist, duration: t.duration }));
      case "search_history": case "search_history_add": case "search_history_remove": case "search_history_clear": {
        mockHistory = cmd === "search_history_clear" ? [] : cmd === "search_history_add" ? [a.entry, ...mockHistory.filter((e) => e.text !== a.entry.text)]
          : cmd === "search_history_remove" ? mockHistory.filter((e) => e.text !== a.entry.text) : mockHistory;
        return mockHistory;
      }
      case "recent_get": case "recent_forget": {
        if (cmd === "recent_forget") mockRecent = a.id ? mockRecent.filter((p) => p.item.id !== a.id) : [];
        return mockRecent;
      }
      case "recent_play": return status;
      case "web_keys_get": return { jamendo: null };
      case "playlists_get": return playlists;
      case "playlist_songs": return playlists.find((x) => x.id === a.id)?.items ?? null;
      case "playlist_save": {
        const p = { ...a.playlist, id: a.playlist.id || `p${Date.now()}` };
        const was = playlists.find((x) => x.id === p.id);
        if (was) p.pictures = [...new Set([was.picture, ...(was.pictures ?? [])])].filter((x) => x && x !== p.picture);
        playlists = playlists.some((x) => x.id === p.id) ? playlists.map((x) => (x.id === p.id ? p : x)) : [p, ...playlists];
        return playlists;
      }
      case "songs_like": {
        const was = playlists.find((x) => x.id === "liked") ?? { id: "liked", name: "Liked songs", icon: "❤️", picture: null, description: "", items: [], source: null, created: 9 };
        const id = (i: any) => i.local ?? i.web?.id ?? i.title;
        const rest = was.items.filter((i: any) => !a.songs.some((s: any) => id(s) === id(i)));
        playlists = [...playlists.filter((x) => x.id !== "liked"), { ...was, items: a.on ? [...a.songs, ...rest] : rest }];
        return playlists;
      }
      case "playlist_delete": playlists = playlists.filter((x) => x.id !== a.id); return playlists;
      // bringing a playlist over: there at once by name, then a song every 300 ms
      case "playlist_import": {
        const names = webTracks.map((w) => ({ title: w.title, artist: w.artist, album: "", duration: w.duration, local: null, web: null as any }));
        const id = `p${Date.now()}`;
        playlists = [{ id, name: "Rock Classics", icon: "🎵", picture: art("rock"), description: "", source: a.input, created: 9, items: names }, ...playlists];
        let done = 0;
        const step = () => {
          emit("sono://import", { id, done, total: names.length, found: done, full: done, running: done < names.length });
          if (done >= names.length) return;
          playlists = playlists.map((p) => (p.id === id ? { ...p, items: p.items.map((x: any, i: number) => (i === done ? { ...x, web: { ...webTracks[i], stream: "x" } } : x)) } : p));
          done++;
          setTimeout(step, 300);
        };
        setTimeout(step, 50);
        return playlists;
      }
      // downloading a playlist: a song every 700 ms (?dl=slow stops halfway, for screenshots)
      case "playlists_offline": return mockOffline;
      case "web_download_all": {
        // a pretend batch: a song every 400 ms, every third one has no free copy
        const total = (a.tracks as unknown[]).length;
        const b = { job: "j1", total, done: 0, saved: 0, kept: 0, none: 0, failed: 0, running: true };
        const step = () => {
          if (b.done < total) { b.done++; if (b.done % 3 === 0) b.none++; else b.saved++; }
          b.running = b.done < total && !(q.get("dl") === "slow" && b.done >= total / 2);
          emit("sono://downloads", { ...b, running: b.done < total });
          if (b.running) setTimeout(step, 400);
        };
        setTimeout(step, 100);
        return "j1";
      }
      case "web_kept": return [];
      case "web_have": return haveIt.has(a.track.id);
      case "web_have_these": return a.tracks.filter((t: { id: string }) => haveIt.has(t.id)).map((t: { id: string }) => t.id);
      case "web_download": case "web_keep": return new Promise((ok) => setTimeout(() => (haveIt.add(a.track.id), ok({ path: "/music/Sono/x.mp3", existed: false })), 1200));
      case "web_downloads": return { songs: ["t1", "t2"], albums: [], playlists: playlists.filter((x) => x.offline).map((x) => x.id), music_dir: "/music" };
      case "playlist_download": {
        if (offline) throw { code: "offline", message: "You're offline." };
        playlists = playlists.map((x) => (x.id === a.id ? { ...x, offline: true } : x));
        const total = playlists.find((x) => x.id === a.id).items.filter((i: any) => i.web && !i.local).length;
        let done = Math.min(total, Number(q.get("have") ?? 0));
        const step = () => {
          const p = { id: a.id, done, total, failed: 0, none: 0, local: 0, running: done < total };
          mockOffline = [...mockOffline.filter((o) => o.id !== a.id), p];
          emit("sono://offline", p);
          if (done < total && !(q.get("dl") === "slow" && done >= total / 2)) { done++; setTimeout(step, 700); }
        };
        setTimeout(step, 50);
        return playlists;
      }
      // ?have=3: that many of its songs are on the device before it's downloaded
      case "playlist_count": {
        const total = playlists.find((x) => x.id === a.id).items.filter((i: any) => i.web && !i.local).length;
        return mockOffline.find((o) => o.id === a.id) ?? { id: a.id, done: Math.min(total, Number(q.get("have") ?? 0)), total, failed: 0, none: 0, local: 0, running: false };
      }
      case "playlist_undownload": playlists = playlists.map((x) => (x.id === a.id ? { ...x, offline: false } : x)); mockOffline = mockOffline.filter((o) => o.id !== a.id); return playlists;
      case "playlist_answer":
        playlists = playlists.map((p) => (p.id !== a.id ? p : { ...p, items: p.items.map((i: any) => (i.title !== a.title || !i.maybe ? i : a.yes ? { ...i, web: i.maybe, duration: i.maybe.duration, maybe: null } : { ...i, maybe: null, declined: true })) }));
        return playlists;
      // the picked song shows at once, and plays after a second (?load=9: after nine)
      case "web_play": case "playlist_play": {
        const w = cmd === "web_play" ? a.tracks[a.start] : playlists.find((p) => p.id === a.id).items[a.start].web;
        if (!w) return status;
        Object.assign(status, { track: { ...w, path: "/c", album_id: `web:${w.id}` }, position: 0, duration: w.duration, loading: true, playing: false });
        emit("sono://status", { ...status });
        return new Promise((ok) => setTimeout(() => ok(Object.assign(status, { loading: false, playing: true })), Number(q.get("load") ?? 1) * 1000));
      }
      case "web_cipher_fetch": {
        if (a.hide && !a.track.downloadable) throw "the artist only allows streaming this song, so Sono can't make a copy of it with a message inside. You can still look inside it";
        // a moment, like a real download; ?fetch=slow keeps it going for screenshots
        return new Promise((ok) => setTimeout(() => ok(`/cache/${a.track.artist} - ${a.track.title}.mp3`), q.get("fetch") === "slow" ? 60_000 : 900));
      }
      case "plugin:window|theme": return q.get("theme") ?? "dark";
      default: return null;
    }
  },
  { shouldMockEvents: true },
);

if (q.get("q")) sessionStorage.setItem("sono.discover.q", q.get("q")!);
else sessionStorage.removeItem("sono.discover.q");
await import("../src/main");
const { app } = await import("../src/lib/store.svelte");
const screen = q.get("screen");
if (screen) app.screen = screen as typeof app.screen;
if (q.get("tab")) app.libraryTab = q.get("tab") as typeof app.libraryTab;
if (q.get("open")) {
  const { web } = await import("../src/lib/web.svelte");
  await web.init();
  web.show(q.get("open")!);
}
if (offline) {
  const { net } = await import("../src/lib/net.svelte");
  net.set(false);
}
if (screen === "cipher" && !q.get("empty")) {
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

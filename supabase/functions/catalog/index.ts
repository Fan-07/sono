// Sono's shared index: one small web service every copy of Sono can ask.
//
// - Song and artist info (from Deezer's free public API), remembered in the database as
//   people search, so popular lookups are answered from here and the database grows into
//   an index of everything Sono users care about. Never audio.
// - Whole Spotify playlists (their embed page only shows 100 songs), when Spotify lets
//   this project's Spotify app read them (SPOTIFY_CLIENT_ID / SPOTIFY_CLIENT_SECRET).
// - Taste transfer codes: leave a bundle under a short code, collect it on another device.
//
// Answers use Deezer's own shapes ({ data: [...] }), so the app reads them with the same
// code it uses when it asks Deezer directly.
//
// Routes (GET unless said):
//   /search?q=            artists + songs (+ the artist's top songs when q is their name)
//   /search?strict=1&q=   songs only, for Deezer's advanced syntax (artist:"x" track:"y")
//   /artist?id=&limit=    an artist's top songs
//   /isrc?code=           the song with this ISRC
//   /spotify?kind=&id=    a Spotify playlist or album as a list of songs
//   POST /transfer        { ...anything } -> { code }
//   /transfer?code=       -> { payload }

import { createClient } from "npm:@supabase/supabase-js@2";

const db = createClient(Deno.env.get("SUPABASE_URL")!, Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!, {
  auth: { persistSession: false },
});

const DEEZER = "https://api.deezer.com";
const DAY = 24 * 60 * 60 * 1000;

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*", "Cache-Control": status === 200 ? "public, max-age=600" : "no-store" },
  });

// ------------------------------------------------------------------ Deezer, trimmed

type DTrack = Record<string, any>;

// only what the app reads: keeps cached answers small
function slimTrack(t: DTrack): DTrack | null {
  if (!t || !t.id || !t.title || t.readable === false) return null;
  return {
    id: t.id,
    title: t.title,
    duration: t.duration ?? 0,
    rank: t.rank ?? 0,
    isrc: t.isrc ?? null,
    link: t.link ?? null,
    preview: t.preview ? "https://www.deezer.com/track/" + t.id : "",
    readable: true,
    artist: { id: t.artist?.id, name: t.artist?.name },
    contributors: Array.isArray(t.contributors) ? t.contributors.map((c: any) => ({ name: c.name })) : undefined,
    album: { id: t.album?.id, title: t.album?.title, cover_xl: t.album?.cover_xl ?? t.album?.cover_big ?? null },
  };
}

function slimArtist(a: DTrack): DTrack | null {
  if (!a || !a.id || !a.name) return null;
  return { id: a.id, name: a.name, nb_fan: a.nb_fan ?? 0, picture_xl: a.picture_xl ?? a.picture_big ?? null };
}

let lastDeezer = 0;
async function deezer(path: string): Promise<any> {
  for (let attempt = 0; attempt < 3; attempt++) {
    const wait = lastDeezer + 110 - Date.now();
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    lastDeezer = Date.now();
    const res = await fetch(DEEZER + path, { headers: { Accept: "application/json" } });
    if (!res.ok) throw new Error(`deezer ${res.status}`);
    const v = await res.json();
    if (v?.error?.code === 4 && attempt < 2) {
      await new Promise((r) => setTimeout(r, 1200));
      continue;
    }
    if (v?.error) throw new Error(`deezer: ${v.error.message}`);
    return v;
  }
  throw new Error("deezer busy");
}

// remember songs and artists for the fuzzy index (best effort: never fails a request)
async function remember(tracks: DTrack[], artists: DTrack[]) {
  try {
    const t = tracks.filter(Boolean).map((x) => ({
      id: x.id,
      title: x.title,
      artist: x.contributors?.length ? x.contributors.map((c: any) => c.name).join(", ") : x.artist?.name ?? "",
      artist_id: x.artist?.id ?? null,
      album: x.album?.title ?? null,
      album_id: x.album?.id ?? null,
      cover: x.album?.cover_xl ?? null,
      duration: x.duration ?? 0,
      rank: x.rank ?? 0,
      isrc: x.isrc ?? null,
      has_preview: !!x.preview,
      link: x.link ?? null,
      updated_at: new Date().toISOString(),
    }));
    if (t.length) await db.from("catalog_tracks").upsert(t, { onConflict: "id", ignoreDuplicates: false });
    const a = artists.filter(Boolean).map((x) => ({ id: x.id, name: x.name, fans: x.nb_fan ?? 0, picture: x.picture_xl ?? null, updated_at: new Date().toISOString() }));
    if (a.length) await db.from("catalog_artists").upsert(a, { onConflict: "id" });
  } catch (_) {
    // the index is a nice-to-have
  }
}

async function cached(key: string, make: () => Promise<unknown>): Promise<unknown> {
  const { data } = await db.from("lookup_cache").select("payload, created_at").eq("key", key).maybeSingle();
  if (data && Date.now() - new Date(data.created_at).getTime() < DAY) return data.payload;
  const payload = await make();
  await db.from("lookup_cache").upsert({ key, payload, created_at: new Date().toISOString() });
  if (Math.random() < 0.02) await db.rpc("sono_tidy");
  return payload;
}

const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");

// ------------------------------------------------------------------ routes

async function search(q: string, strict: boolean) {
  const key = (strict ? "strict:" : "search:") + q.toLowerCase().trim();
  try {
    return await cached(key, async () => {
      if (strict) {
        const t = await deezer(`/search/track?q=${encodeURIComponent(q)}&limit=10`);
        const tracks = (t.data ?? []).map(slimTrack).filter(Boolean);
        await remember(tracks, []);
        return { tracks: { data: tracks } };
      }
      const [a, t] = await Promise.all([
        deezer(`/search/artist?q=${encodeURIComponent(q)}&limit=6`),
        deezer(`/search/track?q=${encodeURIComponent(q)}&limit=30`),
      ]);
      const artists = (a.data ?? []).map(slimArtist).filter(Boolean);
      let tracks = (t.data ?? []).map(slimTrack).filter(Boolean);
      const named = artists.find((x: any) => fold(x.name) === fold(q));
      if (named) {
        const top = ((await deezer(`/artist/${named.id}/top?limit=15`)).data ?? []).map(slimTrack).filter(Boolean);
        const have = new Set(top.map((x: any) => x.id));
        tracks = [...top, ...tracks.filter((x: any) => !have.has(x.id))];
      }
      await remember(tracks, artists);
      return { artists: { data: artists }, tracks: { data: tracks } };
    });
  } catch (_) {
    // Deezer unreachable: answer from what's been remembered
    const [{ data: ta }, { data: aa }] = await Promise.all([
      db.rpc("sono_search_tracks", { q, max: 30 }),
      strict ? Promise.resolve({ data: [] }) : db.rpc("sono_search_artists", { q, max: 6 }),
    ]);
    const tracks = (ta ?? []).map(fromRow);
    const artists = (aa ?? []).map((r: any) => ({ id: r.id, name: r.name, nb_fan: r.fans, picture_xl: r.picture }));
    if (!tracks.length && !artists.length) return { error: "nothing found and the catalog is unreachable" };
    return strict ? { tracks: { data: tracks } } : { artists: { data: artists }, tracks: { data: tracks } };
  }
}

function fromRow(r: any) {
  return {
    id: r.id,
    title: r.title,
    duration: r.duration,
    rank: r.rank,
    isrc: r.isrc,
    link: r.link,
    preview: r.has_preview ? "https://www.deezer.com/track/" + r.id : "",
    readable: true,
    artist: { id: r.artist_id, name: r.artist },
    album: { id: r.album_id, title: r.album, cover_xl: r.cover },
  };
}

async function artistTop(id: string, limit: number) {
  return await cached(`artist:${id}:${limit}`, async () => {
    const v = await deezer(`/artist/${encodeURIComponent(id)}/top?limit=${limit}`);
    const tracks = (v.data ?? []).map(slimTrack).filter(Boolean);
    await remember(tracks, []);
    return { data: tracks };
  });
}

async function byIsrc(code: string) {
  const { data } = await db.from("catalog_tracks").select("*").eq("isrc", code.toUpperCase()).order("rank", { ascending: false }).limit(1);
  if (data?.length) return fromRow(data[0]);
  const v = slimTrack(await deezer(`/track/isrc:${encodeURIComponent(code)}`));
  if (!v) return { error: "not found" };
  await remember([v], []);
  return v;
}

// ------------------------------------------------------------------ Spotify playlists

let spotifyToken: { value: string; until: number } | null = null;

async function spotifyAuth(): Promise<string> {
  if (spotifyToken && spotifyToken.until > Date.now() + 60_000) return spotifyToken.value;
  const id = Deno.env.get("SPOTIFY_CLIENT_ID"), secret = Deno.env.get("SPOTIFY_CLIENT_SECRET");
  if (!id || !secret) throw new Error("no Spotify app set up");
  const res = await fetch("https://accounts.spotify.com/api/token", {
    method: "POST",
    headers: { Authorization: "Basic " + btoa(`${id}:${secret}`), "Content-Type": "application/x-www-form-urlencoded" },
    body: "grant_type=client_credentials",
  });
  if (!res.ok) throw new Error(`spotify token ${res.status}`);
  const v = await res.json();
  spotifyToken = { value: v.access_token, until: Date.now() + (v.expires_in ?? 3600) * 1000 };
  return spotifyToken.value;
}

async function spotifyGet(url: string) {
  const res = await fetch(url, { headers: { Authorization: `Bearer ${await spotifyAuth()}` } });
  if (!res.ok) throw new Error(`spotify ${res.status}`);
  return await res.json();
}

const song = (t: any, albumName?: string) =>
  t && t.name
    ? {
      title: t.name,
      artist: (t.artists ?? []).map((a: any) => a.name).join(", "),
      album: t.album?.name ?? albumName ?? "",
      duration: (t.duration_ms ?? 0) / 1000,
      isrc: t.external_ids?.isrc ?? null,
    }
    : null;

async function spotifyList(kind: string, id: string) {
  if (!/^[A-Za-z0-9]{10,40}$/.test(id)) return { error: "bad id" };
  return await cached(`spotify:${kind}:${id}`, async () => {
    const base = "https://api.spotify.com/v1";
    if (kind === "album") {
      const a = await spotifyGet(`${base}/albums/${id}`);
      const songs = (a.tracks?.items ?? []).map((t: any) => song(t, a.name)).filter(Boolean);
      let next = a.tracks?.next;
      while (next && songs.length < 2000) {
        const p = await spotifyGet(next);
        songs.push(...(p.items ?? []).map((t: any) => song(t, a.name)).filter(Boolean));
        next = p.next;
      }
      return { name: a.name, picture: a.images?.[0]?.url ?? null, songs };
    }
    const p = await spotifyGet(`${base}/playlists/${id}?fields=name,images`);
    const songs: any[] = [];
    // /items is the current name; /tracks the older one
    let next: string | null = `${base}/playlists/${id}/items?limit=100`;
    let first = true;
    while (next && songs.length < 10000) {
      let page;
      try {
        page = await spotifyGet(next);
      } catch (e) {
        if (!first) throw e;
        page = await spotifyGet(`${base}/playlists/${id}/tracks?limit=100`);
      }
      first = false;
      for (const it of page.items ?? []) {
        const s = song(it.item ?? it.track);
        if (s) songs.push(s);
      }
      next = page.next;
    }
    return { name: p.name, picture: p.images?.[0]?.url ?? null, songs };
  });
}

// ------------------------------------------------------------------ transfer codes

const ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no 0/O, 1/I

function newCode(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(8));
  const c = Array.from(bytes, (b) => ALPHABET[b % ALPHABET.length]).join("");
  return c.slice(0, 4) + "-" + c.slice(4);
}

async function transferPut(req: Request) {
  const text = await req.text();
  if (text.length > 4 * 1024 * 1024) return json({ error: "too big" }, 413);
  let payload;
  try {
    payload = JSON.parse(text);
  } catch {
    return json({ error: "not JSON" }, 400);
  }
  for (let i = 0; i < 5; i++) {
    const code = newCode();
    const { error } = await db.from("transfers").insert({ code: code.replace("-", ""), payload });
    if (!error) {
      if (Math.random() < 0.1) await db.rpc("sono_tidy");
      return json({ code });
    }
  }
  return json({ error: "couldn't make a code" }, 500);
}

async function transferGet(code: string) {
  const c = code.toUpperCase().replace(/[^A-Z0-9]/g, "");
  const { data } = await db.from("transfers").select("payload, expires_at").eq("code", c).maybeSingle();
  if (!data || new Date(data.expires_at).getTime() < Date.now()) return json({ error: "no transfer has that code (they last a week)" }, 404);
  return new Response(JSON.stringify({ payload: data.payload }), { headers: { "Content-Type": "application/json", "Cache-Control": "no-store" } });
}

// ------------------------------------------------------------------ serve

Deno.serve(async (req) => {
  const url = new URL(req.url);
  const route = url.pathname.replace(/^\/(functions\/v1\/)?catalog/, "") || "/";
  const p = url.searchParams;
  try {
    if (route === "/transfer") return req.method === "POST" ? await transferPut(req) : await transferGet(p.get("code") ?? "");
    if (req.method !== "GET") return json({ error: "GET only" }, 405);
    switch (route) {
      case "/search": {
        const q = (p.get("q") ?? "").trim().slice(0, 200);
        if (!q) return json({ artists: { data: [] }, tracks: { data: [] } });
        return json(await search(q, p.get("strict") === "1"));
      }
      case "/artist":
        return json(await artistTop(p.get("id") ?? "", Math.min(100, Number(p.get("limit") ?? 50) || 50)));
      case "/isrc":
        return json(await byIsrc(p.get("code") ?? ""));
      case "/spotify":
        return json(await spotifyList(p.get("kind") === "album" ? "album" : "playlist", p.get("id") ?? ""));
      case "/health":
        return json({ ok: true });
    }
    return json({ error: "no such route" }, 404);
  } catch (e) {
    // 200 with an error: the app falls back to asking Deezer itself, and doesn't take
    // one failed lookup to mean the whole index is down
    return json({ error: String((e as Error).message ?? e) });
  }
});

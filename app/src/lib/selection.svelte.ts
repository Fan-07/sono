// Picking many songs: `Picking` is the ticks themselves (playlists, search and Up next each have
// their own), and `selection` is Library's, with what can be done there: rename, merge, "Edit info".
import type { Album, TagEdit, Track } from "./api";

export class Picking {
  /** Selecting right now: taps pick songs instead of playing them. */
  on = $state(false);
  ids = $state<Set<string>>(new Set());
  /** The last song tapped, for Shift-click ranges. */
  private last: string | null = null;

  start(ids: string[] = []) {
    this.on = true;
    this.ids = new Set(ids);
    this.last = ids[ids.length - 1] ?? null;
  }

  stop() {
    this.on = false;
    this.ids = new Set();
    this.last = null;
  }

  /** Pick or unpick one song; with Shift, everything from the last one to it. */
  toggle(id: string, list: string[] = [], range = false) {
    const next = new Set(this.ids);
    const a = range && this.last ? list.indexOf(this.last) : -1;
    const b = list.indexOf(id);
    if (a >= 0 && b >= 0) for (const x of list.slice(Math.min(a, b), Math.max(a, b) + 1)) next.add(x);
    else if (!next.delete(id)) next.add(id);
    this.last = id;
    this.ids = next;
  }

  /** Pick a whole group (an album), or unpick it if all of it already was. */
  toggleAll(ids: string[]) {
    const next = new Set(this.ids);
    const all = ids.length > 0 && ids.every((x) => next.has(x));
    for (const x of ids) if (all) next.delete(x); else next.add(x);
    this.ids = next;
  }
}

class Selection extends Picking {
  /** The songs whose info is being edited (null: the sheet is closed). */
  editing = $state<string[] | null>(null);
}

export const selection = new Selection();

export type Field = "title" | "artist" | "album" | "album_artist" | "genre" | "year";

/** What the Rename box is renaming, or null when it's closed. */
export type Renaming = { kind: "song"; id: string } | { kind: "album" | "artist"; album: string };
export const dialogs = $state<{ rename: Renaming | null; merge: string[] | null }>({ rename: null, merge: null });

/** What all these songs share for a field, or null when they differ. */
export function shared(tracks: Track[], f: Exclude<Field, "genre">): string | null {
  const all = new Set(tracks.map((t) => String(t[f] ?? "")));
  return all.size === 1 ? [...all][0] : null;
}

/** The change to send: only boxes that were filled in and say something new. */
export function changes(form: Partial<Record<Field, string>>, tracks: Track[]): TagEdit {
  const out: TagEdit = {};
  for (const f of ["title", "artist", "album", "album_artist", "genre"] as const) {
    const v = form[f]?.trim();
    if (v && (f === "genre" || shared(tracks, f) !== v)) out[f] = v;
  }
  const y = form.year?.trim();
  if (y && /^\d{1,4}$/.test(y) && Number(y) > 0 && shared(tracks, "year") !== y) out.year = Number(y);
  return out;
}

/** Between the names in "A, B feat. C" (the same as `name_ends` in the backend). */
const BETWEEN = /, |; | [([](?:feat|ft\.)| feat\.? | ft\.? | featuring /i;

/** Whose song it is: the first name, without the guests. Songs with the same album name and
 *  the same lead are one album. */
export function lead(artist: string): string {
  return artist.split(BETWEEN)[0].trim() || artist;
}
const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** Whether an artist is one of the names on a song. */
export function sings(artists: string, name: string): boolean {
  const all = artists.toLowerCase(), one = name.trim().toLowerCase();
  if (!one) return false;
  if (all === one) return true;
  const safe = one.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return new RegExp(`(^|${BETWEEN.source}|\\. )${safe}($|[)\\]]|${BETWEEN.source})`).test(all);
}

/** When songs by different artists get one album name, they'd still show up as several albums.
 *  This is the album artist that keeps them together: the owner of the album that already has
 *  that name, or "Various Artists". Undefined when there's nothing to keep together. */
export function ownerFor(tracks: Track[], edit: TagEdit, albums: Album[]): string | undefined {
  if (!edit.album || edit.album_artist) return undefined;
  const owners = new Set(tracks.map((t) => {
    const was = t.album_artist || "";
    // (the same rule as the backend: an album artist that repeats the artist follows it)
    const follows = same(was, t.artist);
    return lead((edit.artist && (!was || follows) ? edit.artist : was || t.artist) ?? "").toLowerCase();
  }));
  if (owners.size < 2) return undefined;
  const there = albums.filter((a) => same(a.title, edit.album!));
  return there.length === 1 && !same(there[0].artist, "Various artists") ? there[0].artist : "Various Artists";
}

/** The album that already has this name, by the same artist: renaming to it means merging. */
export function twin(album: Album, name: string, albums: Album[]): Album | undefined {
  return albums.find((a) => a.id !== album.id && same(a.title, name) && same(lead(a.artist), lead(album.artist)));
}

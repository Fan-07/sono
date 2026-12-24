// Picking many songs in Library, and the "Edit info" sheet that changes them all at once.
import type { TagEdit, Track } from "./api";

class Selection {
  /** Selecting right now: taps pick songs instead of playing them. */
  on = $state(false);
  ids = $state<Set<string>>(new Set());
  /** The songs whose info is being edited (null: the sheet is closed). */
  editing = $state<string[] | null>(null);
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

export const selection = new Selection();

export type Field = "title" | "artist" | "album" | "album_artist" | "genre" | "year";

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

/** Whether these songs, given one album name, would still show up as several albums because
 *  they belong to different artists. Then the album needs an artist of its own. */
export function wouldSplit(tracks: Track[], edit: TagEdit): boolean {
  if (!edit.album || edit.album_artist) return false;
  const owners = new Set(tracks.map((t) => {
    const was = t.album_artist || "";
    // (the same rule as the backend: an album artist that repeats the artist follows it)
    const follows = was.toLowerCase() === t.artist.toLowerCase();
    return ((edit.artist && (!was || follows) ? edit.artist : was || t.artist) ?? "").toLowerCase();
  }));
  return owners.size > 1;
}
